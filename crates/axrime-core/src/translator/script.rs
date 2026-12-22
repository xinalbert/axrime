use std::cmp::Reverse;

use crate::bigram::Continuations;
use crate::{BigramModel, Candidate, MatchKind, PinyinDictionary};

use super::sentence::SentenceMode;
use super::{ordered_candidates, sentence};

pub(crate) fn prepend_personal_matches(
    dictionary: &PinyinDictionary,
    input: &str,
    candidates: &mut Vec<Candidate>,
) -> usize {
    if input.is_empty() || input.ends_with('\'') {
        return 0;
    }
    let graph = dictionary.graph(input);
    let entries = dictionary.lookup(&graph, 0);
    let matches = entries
        .into_iter()
        .filter(|&(end, _)| end == input.len())
        .map(|(end, entry)| (MatchKind::Exact, end, entry));
    let mut personal = ordered_candidates(matches, dictionary.sort_order());
    if personal.is_empty() {
        return 0;
    }
    candidates.retain(|candidate| {
        candidate.input_range.end < input.len()
            || !personal.iter().any(|entry| candidate.text == entry.text)
    });
    let count = personal.len();
    personal.append(candidates);
    *candidates = personal;
    count
}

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
        let exact_count =
            candidates.partition_point(|candidate| candidate.match_kind == MatchKind::Exact);
        if let Some(continuations) = continuations {
            rank_by_context(&mut candidates[..exact_count], continuations);
        }
        if exact_count < candidates.len() && !input.ends_with('\'') {
            let sentences = sentence::compose(
                dictionary,
                &graph,
                &entries,
                model,
                continuations,
                input.len(),
                SentenceMode::AlongsideWords(&candidates[..exact_count]),
            );
            // Keep the full matches and leading segmented choices in their existing slots.
            let remaining_at = (exact_count + 2).min(candidates.len());
            candidates.splice(remaining_at..remaining_at, sentences);
        }
        return candidates;
    }
    let sentences = sentence::compose(
        dictionary,
        &graph,
        &entries,
        model,
        continuations,
        input.len(),
        SentenceMode::Ordinary,
    );
    if !sentences.is_empty() {
        insert_sentences(&mut candidates, sentences);
        return candidates;
    }

    // A trailing separator starts the next syllable. Keep the clean prefix choices while it is empty.
    if input.ends_with('\'') {
        return candidates;
    }
    let Some(graph) = dictionary.correction_graph(input, &graph) else {
        return candidates;
    };
    let target = graph.len() - 1;
    let entries = dictionary.lookup(&graph, 0);
    let matches = entries
        .iter()
        .filter(|&&(end, _)| end == target)
        .map(|&(_, entry)| (MatchKind::Correction, input.len(), entry));
    let mut corrected = ordered_candidates(matches, dictionary.sort_order());
    if corrected.is_empty() {
        let sentences = sentence::compose(
            dictionary,
            &graph,
            &entries,
            model,
            continuations,
            input.len(),
            SentenceMode::Corrected,
        );
        insert_sentences(&mut candidates, sentences);
        return candidates;
    }
    if let Some(continuations) = continuations {
        rank_by_context(&mut corrected, continuations);
    }
    corrected.append(&mut candidates);
    corrected
}

fn insert_sentences(candidates: &mut Vec<Candidate>, sentences: Vec<Candidate>) {
    let mut sentences = sentences.into_iter();
    if let Some(best) = sentences.next() {
        // Keep the leading partial choices accessible for segmented selection.
        let remaining_at = 1 + candidates.len().min(2);
        candidates.insert(0, best);
        candidates.splice(remaining_at..remaining_at, sentences);
    }
}

pub(crate) fn add_fallback(
    dictionary: &PinyinDictionary,
    input: &str,
    model: Option<&BigramModel>,
    previous_word: Option<&str>,
    candidates: &mut Vec<Candidate>,
) {
    if input.is_empty()
        || candidates
            .iter()
            .any(|candidate| candidate.input_range.end == input.len())
    {
        return;
    }
    let mut partial = Vec::new();
    if !input.ends_with('\'') {
        let graph = dictionary.fuzzy_graph(input);
        let entries = dictionary.lookup(&graph, 0);
        let mut fuzzy = ordered_candidates(
            entries
                .iter()
                .filter(|&&(end, _)| end == input.len())
                .map(|&(end, entry)| (MatchKind::Fuzzy, end, entry)),
            dictionary.sort_order(),
        );
        let continuations = model.and_then(|model| model.after(previous_word?));
        if fuzzy.is_empty() && graph.iter().flatten().any(|edge| edge.end == input.len()) {
            fuzzy = sentence::compose(
                dictionary,
                &graph,
                &entries,
                model,
                continuations,
                input.len(),
                SentenceMode::Fuzzy,
            );
        } else if let Some(continuations) = continuations {
            rank_by_context(&mut fuzzy, continuations);
        }
        if fuzzy.is_empty() && candidates.is_empty() {
            partial = ordered_candidates(
                entries
                    .into_iter()
                    .map(|(end, entry)| (MatchKind::Fuzzy, end, entry)),
                dictionary.sort_order(),
            );
        }
        // Keep Space on the existing partial match when the normal lookup found one.
        let index = candidates.len().min(1);
        candidates.splice(index..index, fuzzy);
    }
    if candidates.is_empty() {
        candidates.push(Candidate {
            text: input.into(),
            code: input.into(),
            input_range: 0..input.len(),
            match_kind: MatchKind::Literal,
        });
    }
    candidates.append(&mut partial);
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
