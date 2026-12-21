mod source;

use std::sync::Arc;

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

#[derive(Debug)]
pub struct TableDictionary {
    name: String,
    version: String,
    sort_order: SortOrder,
    entries: Vec<Entry>,
}

impl TableDictionary {
    pub fn parse(source: &str) -> Result<Self, DictionaryError> {
        source::parse(source)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub(crate) fn sort_order(&self) -> SortOrder {
        self.sort_order
    }

    pub(crate) fn prefix_matches(&self, prefix: &str) -> impl Iterator<Item = &Entry> {
        let start = self
            .entries
            .partition_point(|entry| entry.code.as_ref() < prefix);
        self.entries[start..]
            .iter()
            .take_while(move |entry| entry.code.starts_with(prefix))
    }
}
