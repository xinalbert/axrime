use std::collections::HashMap;
use std::sync::Arc;

use crate::{Candidate, MatchKind, TableDictionary};

/// A read-only reverse index from candidate text to auxiliary codes.
#[derive(Debug)]
pub struct AuxiliaryCodes {
    by_text: HashMap<Arc<str>, Vec<Arc<str>>>,
}

impl AuxiliaryCodes {
    pub fn new(table: &TableDictionary) -> Self {
        let mut by_text: HashMap<_, Vec<_>> = HashMap::new();
        for entry in table.prefix_matches("") {
            let codes = by_text.entry(entry.text.clone()).or_default();
            if codes.last() != Some(&entry.code) {
                codes.push(entry.code.clone());
            }
        }
        Self { by_text }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.by_text.is_empty()
    }

    pub(crate) fn matches(&self, text: &str, prefix: &str) -> bool {
        self.by_text.get(text).is_some_and(|codes| {
            let start = codes.partition_point(|code| code.as_ref() < prefix);
            codes
                .get(start)
                .is_some_and(|code| code.starts_with(prefix))
        })
    }

    pub(crate) fn filter(&self, candidates: &mut Vec<Candidate>, prefix: &str, input_len: usize) {
        candidates.retain(|candidate| {
            candidate.input_range.end == input_len
                && matches!(
                    candidate.match_kind,
                    MatchKind::Exact
                        | MatchKind::Fuzzy
                        | MatchKind::FuzzySpelling
                        | MatchKind::Abbreviation
                        | MatchKind::Correction
                )
                && self.matches(&candidate.text, prefix)
        });
    }
}
