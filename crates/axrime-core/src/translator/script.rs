use std::cmp::Reverse;

use crate::bigram::Continuations;
use crate::{BigramModel, Candidate, MatchKind, PinyinDictionary};

use super::{ordered_candidates, sentence};

pub(crate) fn translate(
    dictionary: &PinyinDictionary,
    input: &str,
    model: Option<&BigramModel>,
    previous_word: Option<&str>,
) -> Vec<Candidate> {
    if input.is_empty() {
        return Vec::new();
    }
    let graph = dictionary.graph(input);
    let continuations = model.and_then(|model| model.after(previous_word?));
    let entries = dictionary.lookup(&graph, 0);
    let matches = entries.iter().map(|&(end, entry)| {
        let kind = if end == input.len() {
            MatchKind::Exact
        } else {
            MatchKind::Partial
        };
        (kind, end, entry)
    });
    let mut candidates = ordered_candidates(matches, dictionary.sort_order());
    let has_exact = candidates
        .first()
        .is_some_and(|candidate| candidate.match_kind == MatchKind::Exact);
    if has_exact {
        if let Some(continuations) = continuations {
            let exact_count =
                candidates.partition_point(|candidate| candidate.match_kind == MatchKind::Exact);
            rank_by_context(&mut candidates[..exact_count], continuations);
        }
        return candidates;
    }
    if let Some(sentence) = sentence::compose(dictionary, &graph, &entries, model, continuations) {
        candidates.insert(0, sentence);
        return candidates;
    }

    let mut matches = dictionary.corrected_entries(input).peekable();
    if matches.peek().is_none() {
        return candidates;
    }
    let matches = matches.map(|entry| (MatchKind::Correction, input.len(), entry));
    let mut corrected = ordered_candidates(matches, dictionary.sort_order());
    if let Some(continuations) = continuations {
        rank_by_context(&mut corrected, continuations);
    }
    corrected.append(&mut candidates);
    corrected
}

fn rank_by_context(candidates: &mut [Candidate], continuations: &Continuations) {
    candidates.sort_by_cached_key(|candidate| {
        Reverse(
            continuations
                .get(candidate.text.as_ref())
                .copied()
                .unwrap_or(0),
        )
    });
}
