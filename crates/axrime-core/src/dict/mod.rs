mod pinyin;
mod source;

use std::sync::Arc;

use crate::spelling::SpellingQuality;

pub use pinyin::PinyinDictionary;
pub(crate) use pinyin::validate_pinyin_code;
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
pub(crate) struct PhraseMatch<'a> {
    pub end: usize,
    pub entry: &'a Entry,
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
