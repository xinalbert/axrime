mod pinyin;
mod source;

use std::sync::Arc;

use crate::spelling::SpellingQuality;

use pinyin::index::PackedEntry;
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
pub(crate) struct Entry {
    pub text: Arc<str>,
    pub code: Arc<str>,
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
}

#[derive(Debug)]
pub struct TableDictionary {
    source: source::DictionarySource,
}

impl TableDictionary {
    pub fn parse(source: &str) -> Result<Self, DictionaryError> {
        let mut source = source::parse(source, |code| {
            if code.bytes().all(|byte| byte.is_ascii_lowercase()) {
                Ok(())
            } else {
                Err("code must contain only a–z")
            }
        })?;
        source
            .entries
            .sort_unstable_by(|left, right| left.code.cmp(&right.code));
        Ok(Self { source })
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
