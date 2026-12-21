use crate::{Candidate, MatchKind, TableDictionary};

use super::ordered_candidates;

pub(crate) fn translate(dictionary: &TableDictionary, input: &str) -> Vec<Candidate> {
    if input.is_empty() {
        return Vec::new();
    }

    let matches = dictionary.prefix_matches(input).map(|entry| {
        let kind = if entry.code.as_ref() == input {
            MatchKind::Exact
        } else {
            MatchKind::Completion
        };
        (kind, input.len(), entry)
    });
    ordered_candidates(matches, dictionary.sort_order())
}
