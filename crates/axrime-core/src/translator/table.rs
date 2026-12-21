use std::collections::HashSet;
use std::sync::Arc;

use crate::dict::SortOrder;
use crate::{Candidate, MatchKind, TableDictionary};

pub(crate) fn translate(dictionary: &TableDictionary, input: &str) -> Vec<Candidate> {
    if input.is_empty() {
        return Vec::new();
    }

    let mut matches: Vec<_> = dictionary
        .prefix_matches(input)
        .map(|entry| (entry.code.as_ref() != input, entry))
        .collect();
    let by_weight = dictionary.sort_order() == SortOrder::ByWeight;
    matches.sort_unstable_by(|(left_completion, left), (right_completion, right)| {
        left_completion
            .cmp(right_completion)
            .then_with(|| {
                if by_weight {
                    right.weight.total_cmp(&left.weight)
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .then_with(|| left.source_index.cmp(&right.source_index))
    });

    let mut seen = HashSet::new();
    matches
        .into_iter()
        .filter(|(_, entry)| seen.insert(entry.text.as_ref()))
        .map(|(completion, entry)| Candidate {
            text: Arc::clone(&entry.text),
            code: Arc::clone(&entry.code),
            input_range: 0..input.len(),
            match_kind: if completion {
                MatchKind::Completion
            } else {
                MatchKind::Exact
            },
        })
        .collect()
}
