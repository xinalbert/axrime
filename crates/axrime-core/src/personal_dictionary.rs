use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::rime_user_dictionary::export_rows;

const VERSION: u32 = 1;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
pub(crate) struct PersonalEntry {
    pub(crate) text: String,
    pub(crate) code: String,
}

impl PersonalEntry {
    fn validate(&self, index: usize) -> Result<(), PersonalDictionaryError> {
        if self.text.is_empty()
            || self.text.trim() != self.text
            || self.text.chars().any(char::is_control)
        {
            return Err(PersonalDictionaryError::InvalidText(index));
        }
        if crate::dict::validate_pinyin_code(&self.code).is_err() {
            return Err(PersonalDictionaryError::InvalidCode(index));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PersonalDictionary {
    version: u32,
    entries: BTreeSet<PersonalEntry>,
}

#[derive(Debug, Serialize)]
pub struct RimePersonalImport {
    pub dictionary: PersonalDictionary,
    pub skipped_lines: Vec<usize>,
}

impl Default for PersonalDictionary {
    fn default() -> Self {
        Self {
            version: VERSION,
            entries: BTreeSet::new(),
        }
    }
}

impl PersonalDictionary {
    pub fn parse(source: &str) -> Result<Self, PersonalDictionaryError> {
        serde_yaml_ng::from_str::<Self>(source)
            .map_err(PersonalDictionaryError::Yaml)?
            .validate()
    }

    /// Preview the TSV produced by `rime_dict_manager --export` for a Pinyin dictionary.
    pub fn preview_rime_export(
        source: &str,
    ) -> Result<RimePersonalImport, PersonalDictionaryError> {
        let rows = export_rows(source).ok_or(PersonalDictionaryError::RimeExportHeader)?;
        let mut dictionary = Self::default();
        let mut skipped_lines = Vec::new();
        for row in rows {
            match row {
                Ok(entry) if dictionary.insert(entry.text, &entry.code).is_ok() => {}
                Ok(entry) => skipped_lines.push(entry.line),
                Err(line) => skipped_lines.push(line),
            }
        }
        Ok(RimePersonalImport {
            dictionary,
            skipped_lines,
        })
    }

    pub fn to_yaml(&self) -> Result<String, PersonalDictionaryError> {
        serde_yaml_ng::to_string(self).map_err(PersonalDictionaryError::Yaml)
    }

    pub fn validate(self) -> Result<Self, PersonalDictionaryError> {
        if self.version != VERSION {
            return Err(PersonalDictionaryError::Version(self.version));
        }
        for (index, entry) in self.entries.iter().enumerate() {
            entry.validate(index + 1)?;
        }
        Ok(self)
    }

    pub fn insert(&mut self, text: &str, code: &str) -> Result<bool, PersonalDictionaryError> {
        let entry = PersonalEntry {
            text: text.into(),
            code: code.into(),
        };
        entry.validate(self.entries.len() + 1)?;
        Ok(self.entries.insert(entry))
    }

    pub fn remove(&mut self, text: &str, code: &str) -> bool {
        self.entries.remove(&PersonalEntry {
            text: text.into(),
            code: code.into(),
        })
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries
            .iter()
            .map(|entry| (entry.text.as_str(), entry.code.as_str()))
    }

    pub(crate) fn entries(&self) -> &BTreeSet<PersonalEntry> {
        &self.entries
    }
}

#[derive(Debug)]
pub enum PersonalDictionaryError {
    Yaml(serde_yaml_ng::Error),
    InvalidText(usize),
    InvalidCode(usize),
    Version(u32),
    RimeExportHeader,
}

impl fmt::Display for PersonalDictionaryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Yaml(error) => error.fmt(formatter),
            Self::InvalidText(index) => {
                write!(formatter, "personal entry {index} has invalid text")
            }
            Self::InvalidCode(index) => write!(
                formatter,
                "personal entry {index} has an invalid pinyin code"
            ),
            Self::Version(version) => write!(
                formatter,
                "unsupported personal dictionary format version {version}"
            ),
            Self::RimeExportHeader => write!(formatter, "expected a Rime user dictionary export"),
        }
    }
}

impl std::error::Error for PersonalDictionaryError {}
