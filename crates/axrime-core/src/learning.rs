use std::cmp::Reverse;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{Candidate, MatchKind};

const VERSION: u32 = 1;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LearnedEntry {
    pub text: String,
    pub code: String,
    pub count: u32,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LearnedFrequencies {
    version: u32,
    entries: Vec<LearnedEntry>,
}

impl Default for LearnedFrequencies {
    fn default() -> Self {
        Self {
            version: VERSION,
            entries: Vec::new(),
        }
    }
}

impl LearnedFrequencies {
    pub fn parse(source: &str) -> Result<Self, LearningError> {
        serde_yaml_ng::from_str::<Self>(source)?.validate()
    }

    pub fn to_yaml(&self) -> Result<String, LearningError> {
        Ok(serde_yaml_ng::to_string(self)?)
    }

    pub fn from_entries(entries: Vec<LearnedEntry>) -> Result<Self, LearningError> {
        Self {
            version: VERSION,
            entries,
        }
        .validate()
    }

    pub fn entries(&self) -> &[LearnedEntry] {
        &self.entries
    }

    /// Apply absolute counts to a cached snapshot.
    pub fn apply_counts(&mut self, updates: Self) {
        for entry in updates.entries {
            match self.entry_index(&entry.text, &entry.code) {
                Ok(index) => self.entries[index].count = entry.count,
                Err(index) => self.entries.insert(index, entry),
            }
        }
    }

    pub fn validate(mut self) -> Result<Self, LearningError> {
        if self.version != VERSION {
            return Err(LearningError::Version(self.version));
        }
        self.entries
            .sort_by(|left, right| (&left.text, &left.code).cmp(&(&right.text, &right.code)));
        for (index, entry) in self.entries.iter().enumerate() {
            if entry.count == 0 || !valid_key(&entry.text, &entry.code) {
                return Err(LearningError::InvalidEntry(index + 1));
            }
        }
        if self
            .entries
            .windows(2)
            .any(|pair| (&pair[0].text, &pair[0].code) == (&pair[1].text, &pair[1].code))
        {
            return Err(LearningError::DuplicateEntry);
        }
        Ok(self)
    }

    fn entry_index(&self, text: &str, code: &str) -> Result<usize, usize> {
        self.entries
            .binary_search_by(|entry| (entry.text.as_str(), entry.code.as_str()).cmp(&(text, code)))
    }

    pub fn count(&self, text: &str, code: &str) -> u32 {
        self.entry_index(text, code)
            .map_or(0, |index| self.entries[index].count)
    }

    pub fn remove(&mut self, text: &str, code: &str) -> bool {
        let Ok(index) = self.entry_index(text, code) else {
            return false;
        };
        self.entries.remove(index);
        true
    }

    /// Apply feedback from a complete dictionary selection.
    pub fn record(&mut self, candidates: &[Candidate]) {
        for (text, code) in candidates.iter().filter_map(Self::selection_key) {
            match self.entry_index(text, code) {
                Ok(index) => {
                    let count = &mut self.entries[index].count;
                    *count = count.saturating_add(1);
                }
                Err(index) => {
                    let entry = LearnedEntry {
                        text: text.into(),
                        code: code.into(),
                        count: 1,
                    };
                    self.entries.insert(index, entry);
                }
            }
        }
    }

    pub fn selection_key(candidate: &Candidate) -> Option<(&str, &str)> {
        let (text, code) = (candidate.text.as_ref(), candidate.code.as_ref());
        (matches!(candidate.match_kind, MatchKind::Exact | MatchKind::Partial)
            && valid_key(text, code))
        .then_some((text, code))
    }

    pub(crate) fn rank_exact(&self, candidates: &mut [Candidate]) {
        if !self.entries.is_empty() && candidates.len() > 1 {
            candidates.sort_by_cached_key(|candidate| {
                Reverse(self.count(&candidate.text, &candidate.code))
            });
        }
    }
}

fn valid_key(text: &str, code: &str) -> bool {
    !text.is_empty()
        && text.len() <= 180
        && text.trim() == text
        && !text.chars().any(char::is_control)
        && code.len() <= 96
        && crate::dict::validate_pinyin_code(code).is_ok()
}

#[derive(Debug)]
pub enum LearningError {
    Yaml(serde_yaml_ng::Error),
    Version(u32),
    InvalidEntry(usize),
    DuplicateEntry,
}

impl From<serde_yaml_ng::Error> for LearningError {
    fn from(error: serde_yaml_ng::Error) -> Self {
        Self::Yaml(error)
    }
}

impl fmt::Display for LearningError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Yaml(error) => error.fmt(formatter),
            Self::Version(version) => {
                write!(formatter, "unsupported learning format version {version}")
            }
            Self::InvalidEntry(index) => write!(formatter, "invalid learned entry {index}"),
            Self::DuplicateEntry => write!(formatter, "duplicate learned entry"),
        }
    }
}

impl std::error::Error for LearningError {}
