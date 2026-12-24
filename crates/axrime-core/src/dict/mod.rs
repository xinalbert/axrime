mod pinyin;
mod source;

use std::sync::Arc;
use std::{
    collections::HashSet,
    fs, io,
    path::{Component, Path},
};

use crate::spelling::SpellingQuality;

use pinyin::index::PackedEntry;
pub(crate) use pinyin::lexicon::{PersonalSyllables, PinyinLexicon};
pub(crate) use pinyin::validate_pinyin_code;
pub use pinyin::{PinyinDictionary, PinyinImportReport};
pub use source::DictionaryError;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SortOrder {
    #[default]
    ByWeight,
    Original,
}

#[derive(Debug)]
pub(crate) struct Entry<S = Arc<str>> {
    pub text: S,
    pub code: S,
    pub weight: f64,
    pub source_index: usize,
}

#[derive(Clone, Copy)]
pub(crate) enum EntryRef<'a> {
    Heap(&'a Entry),
    Packed(PackedEntry<'a>),
}

impl<'a> EntryRef<'a> {
    pub fn text(self) -> &'a str {
        match self {
            Self::Heap(entry) => &entry.text,
            Self::Packed(entry) => entry.text(),
        }
    }

    pub fn code(self) -> &'a str {
        match self {
            Self::Heap(entry) => &entry.code,
            Self::Packed(entry) => entry.code(),
        }
    }

    pub fn weight(self) -> f64 {
        match self {
            Self::Heap(entry) => entry.weight,
            Self::Packed(entry) => entry.weight(),
        }
    }

    pub fn source_index(self) -> usize {
        match self {
            Self::Heap(entry) => entry.source_index,
            Self::Packed(entry) => entry.source_index(),
        }
    }

    pub fn text_and_code(self) -> (Arc<str>, Arc<str>) {
        match self {
            Self::Heap(entry) => (Arc::clone(&entry.text), Arc::clone(&entry.code)),
            Self::Packed(entry) => (entry.text().into(), entry.code().into()),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PhraseMatch<'a> {
    pub end: usize,
    pub entry: EntryRef<'a>,
    pub quality: SpellingQuality,
    pub personal: bool,
}

#[derive(Debug)]
pub struct TableDictionary {
    source: source::DictionarySource,
}

impl TableDictionary {
    pub fn parse(source: &str) -> Result<Self, DictionaryError> {
        let source = source::parse(source, |code| {
            if code.bytes().all(|byte| byte.is_ascii_lowercase()) {
                Ok(())
            } else {
                Err("code must contain only a–z")
            }
        })?;
        Ok(Self::from_source(source))
    }

    fn from_source(mut source: source::DictionarySource) -> Self {
        source
            .entries
            .sort_unstable_by(|left, right| left.code.cmp(&right.code));
        Self { source }
    }

    pub fn name(&self) -> &str {
        &self.source.name
    }

    pub fn version(&self) -> &str {
        &self.source.version
    }

    pub(crate) fn sort_order(&self) -> SortOrder {
        self.source.sort_order
    }

    pub(crate) fn prefix_matches(&self, prefix: &str) -> impl Iterator<Item = &Entry> {
        let entries = &self.source.entries;
        let start = entries.partition_point(|entry| entry.code.as_ref() < prefix);
        entries[start..]
            .iter()
            .take_while(move |entry| entry.code.starts_with(prefix))
    }
}

/// A word table for direct typing and completion with the German alphabet.
#[derive(Debug)]
pub struct GermanDictionary(pub(crate) TableDictionary);

impl GermanDictionary {
    pub fn parse(yaml: &str) -> Result<Self, DictionaryError> {
        let mut source = source::parse::<Arc<str>>(yaml, |code| {
            if code.chars().all(Self::accepts_letter) {
                Ok(())
            } else {
                Err("German codes must contain only letters of the German alphabet")
            }
        })?;
        if source.entries.is_empty() {
            return Err(DictionaryError::header("German dictionary has no entries"));
        }
        for entry in &mut source.entries {
            entry.code = entry.code.to_lowercase().into();
        }
        Ok(Self(TableDictionary::from_source(source)))
    }

    pub(crate) fn accepts_letter(ch: char) -> bool {
        ch.is_ascii_alphabetic() || matches!(ch, 'ä' | 'ö' | 'ü' | 'Ä' | 'Ö' | 'Ü' | 'ß' | 'ẞ')
    }
}

/// Word conversions indexed by a hiragana reading.
#[derive(Debug)]
pub struct JapaneseDictionary(pub(crate) TableDictionary);

impl JapaneseDictionary {
    pub fn parse(yaml: &str) -> Result<Self, DictionaryError> {
        let source = source::parse(yaml, |code| {
            if code
                .chars()
                .all(|ch| matches!(ch, 'ぁ'..='ゖ' | 'ゝ' | 'ゞ' | 'ー'))
            {
                Ok(())
            } else {
                Err("Japanese readings must use hiragana")
            }
        })?;
        if source.entries.is_empty() {
            return Err(DictionaryError::header(
                "Japanese dictionary has no entries",
            ));
        }
        Ok(Self(TableDictionary::from_source(source)))
    }
}

/// An independently imported Rime table for Latin spelling in a phonetic session.
#[derive(Debug)]
pub struct EnglishDictionary(pub(crate) TableDictionary);

impl EnglishDictionary {
    /// Load a Rime root table and the tables it imports from its directory.
    pub fn load(path: &Path) -> io::Result<Self> {
        let invalid = |error| io::Error::new(io::ErrorKind::InvalidData, error);
        let directory = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .canonicalize()?;
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| invalid("expected a UTF-8 dictionary file name"))?;
        let mut pending = vec![name.to_owned()];
        let mut seen = HashSet::new();
        let mut sources = Vec::new();
        while let Some(name) = pending.pop() {
            if !seen.insert(name.clone()) {
                continue;
            }
            if seen.len() > 256
                || name.contains('\\')
                || name.split('/').any(str::is_empty)
                || !Path::new(&name)
                    .components()
                    .all(|part| matches!(part, Component::Normal(_)))
            {
                return Err(invalid("invalid English dictionary import path or count"));
            }
            let file = directory.join(&name).canonicalize()?;
            if !file.starts_with(&directory) {
                return Err(invalid(
                    "English dictionary import is outside the dictionary directory",
                ));
            }
            let yaml = fs::read_to_string(file)?;
            let imports = source::imported_tables(&yaml).map_err(|error| {
                io::Error::new(io::ErrorKind::InvalidData, error.in_file(&name))
            })?;
            pending.extend(imports.into_iter().map(|id| format!("{id}.dict.yaml")));
            sources.push((name, yaml));
        }
        let files: Vec<_> = sources
            .iter()
            .map(|(name, yaml)| (name.as_str(), yaml.as_str()))
            .collect();
        Self::parse_tables(&files).map_err(io::Error::other)
    }

    /// Resolve imports against the supplied tables and fold ASCII codes to lowercase.
    /// Codes that cannot be typed as letters in full pinyin are skipped.
    pub fn parse_tables(files: &[(&str, &str)]) -> Result<Self, DictionaryError> {
        let (mut source, _) = pinyin::merge_tables::<Arc<str>>(files, |code| {
            if code.bytes().all(|byte| byte.is_ascii_alphabetic()) {
                Ok(())
            } else {
                Err("English code must contain only ASCII letters")
            }
        })?;
        for (index, entry) in source.entries.iter_mut().enumerate() {
            if entry.code.bytes().any(|byte| byte.is_ascii_uppercase()) {
                entry.code = entry.code.to_ascii_lowercase().into();
            }
            entry.source_index = index;
        }
        if source.entries.is_empty() {
            return Err(DictionaryError::header(
                "English tables contain no supported entries",
            ));
        }
        Ok(Self(TableDictionary::from_source(source)))
    }

    pub(crate) fn exact(&self, code: &str) -> Option<&Entry> {
        self.0
            .prefix_matches(code)
            .take_while(|entry| entry.code.as_ref() == code)
            .max_by(|left, right| {
                let order = match self.0.sort_order() {
                    SortOrder::ByWeight => left.weight.total_cmp(&right.weight),
                    SortOrder::Original => std::cmp::Ordering::Equal,
                };
                order.then_with(|| right.source_index.cmp(&left.source_index))
            })
    }
}
