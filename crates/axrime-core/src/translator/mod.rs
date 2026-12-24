use std::collections::HashSet;

use crate::dict::{PhraseMatch, SortOrder};
use crate::{Candidate, MatchKind};

pub(crate) mod emoji;
pub(crate) mod mixed;
pub(crate) mod script;
mod sentence;
pub(crate) mod shortcut;
pub(crate) mod table;
pub(crate) mod utility;

fn ordered_candidates<'a>(
    matches: impl IntoIterator<Item = (MatchKind, PhraseMatch<'a>)>,
    sort_order: SortOrder,
) -> Vec<Candidate> {
    ranked_candidates(matches, sort_order).collect()
}

fn ranked_candidates<'a>(
    matches: impl IntoIterator<Item = (MatchKind, PhraseMatch<'a>)>,
    sort_order: SortOrder,
) -> impl Iterator<Item = Candidate> {
    let mut matches: Vec<_> = matches
        .into_iter()
        .map(|(kind, word)| {
            (
                kind,
                word,
                word.quality.adjusted_weight(word.entry.weight()),
            )
        })
        .collect();
    let is_completion = |kind| kind == MatchKind::Completion;
    let source_priority = |kind, personal| match (kind, personal) {
        (MatchKind::Abbreviation | MatchKind::FuzzySpelling | MatchKind::Partial, true) => 2,
        (_, true) => 0,
        (_, false) => 1,
    };
    matches.sort_unstable_by(
        |(left_kind, left, left_weight), (right_kind, right, right_weight)| {
            right
                .end
                .cmp(&left.end)
                .then_with(|| is_completion(*left_kind).cmp(&is_completion(*right_kind)))
                .then_with(|| {
                    source_priority(*left_kind, left.personal)
                        .cmp(&source_priority(*right_kind, right.personal))
                })
                .then_with(|| match sort_order {
                    SortOrder::ByWeight => right_weight.total_cmp(left_weight),
                    SortOrder::Original => std::cmp::Ordering::Equal,
                })
                .then_with(|| {
                    left.quality
                        .log_penalty()
                        .total_cmp(&right.quality.log_penalty())
                })
                .then_with(|| left.entry.source_index().cmp(&right.entry.source_index()))
        },
    );

    let mut seen = HashSet::new();
    matches
        .into_iter()
        .filter(move |(_, word, _)| seen.insert((word.entry.text(), word.end)))
        .map(|(match_kind, word, _)| {
            let (text, code) = word.entry.text_and_code();
            Candidate {
                text,
                code,
                input_range: 0..word.end,
                match_kind,
            }
        })
}
