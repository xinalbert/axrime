use std::collections::HashSet;
use std::sync::Arc;

use crate::dict::{Entry, SortOrder};
use crate::{Candidate, MatchKind};

pub(crate) mod emoji;
pub(crate) mod mixed;
pub(crate) mod script;
mod sentence;
pub(crate) mod shortcut;
pub(crate) mod table;
pub(crate) mod utility;

fn ordered_candidates<'a>(
    matches: impl IntoIterator<Item = (MatchKind, usize, &'a Entry)>,
    sort_order: SortOrder,
) -> Vec<Candidate> {
    let mut matches: Vec<_> = matches.into_iter().collect();
    let is_completion = |kind| kind == MatchKind::Completion;
    matches.sort_unstable_by(
        |(left_kind, left_end, left), (right_kind, right_end, right)| {
            right_end
                .cmp(left_end)
                .then_with(|| is_completion(*left_kind).cmp(&is_completion(*right_kind)))
                .then_with(|| match sort_order {
                    SortOrder::ByWeight => right.weight.total_cmp(&left.weight),
                    SortOrder::Original => std::cmp::Ordering::Equal,
                })
                .then_with(|| left.source_index.cmp(&right.source_index))
        },
    );

    let mut seen = HashSet::new();
    matches
        .into_iter()
        .filter(|(_, end, entry)| seen.insert((entry.text.as_ref(), *end)))
        .map(|(match_kind, end, entry)| Candidate {
            text: Arc::clone(&entry.text),
            code: Arc::clone(&entry.code),
            input_range: 0..end,
            match_kind,
        })
        .collect()
}
