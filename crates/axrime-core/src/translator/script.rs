use std::{cmp::Reverse, collections::HashSet};

use crate::bigram::Continuations;
use crate::dict::{PhraseMatch, PinyinDictionary, PinyinLexicon};
use crate::spelling::{SpellingKind, SpellingQuality};
use crate::{AuxiliaryCodes, BigramModel, Candidate, MatchKind, PinyinLayout};

use super::sentence::SentenceMode;
use super::{ordered_candidates, ranked_candidates, sentence};

const PHRASE_EXTENSION_LIMIT: usize = 7;

fn dictionary_match_kind(word: PhraseMatch<'_>, input_len: usize) -> MatchKind {
    if word.quality.corrections != 0 {
        return MatchKind::Correction;
    }
    match word.quality.kind {
        SpellingKind::Normal if word.end == input_len => MatchKind::Exact,
        SpellingKind::Normal => MatchKind::Partial,
        SpellingKind::Fuzzy => MatchKind::FuzzySpelling,
        SpellingKind::Abbreviation => MatchKind::Abbreviation,
    }
}

pub(crate) fn translate(
    dictionary: PinyinLexicon<'_>,
    input: &str,
    layout: PinyinLayout,
    model: Option<&BigramModel>,
    previous_word: Option<&str>,
) -> Vec<Candidate> {
    if input.is_empty() {
        return Vec::new();
    }
    let graph = dictionary.syllables().graph(input, layout, false);
    let continuations = model.and_then(|model| model.after(previous_word?));
    let entries = dictionary.lookup(&graph, 0);
    let matches = entries
        .iter()
        .map(|&word| (dictionary_match_kind(word, input.len()), word));
    let mut candidates = ordered_candidates(matches, dictionary.system.sort_order());
    let full_count =
        candidates.partition_point(|candidate| candidate.input_range.end == input.len());
    if full_count != 0 {
        if let Some(continuations) = continuations {
            let personal = dictionary.personal_exact_count(&candidates[..full_count]);
            rank_by_context(&mut candidates[personal..full_count], continuations);
        }
        if full_count < candidates.len() && !input.ends_with('\'') {
            let sentences = sentence::compose(
                dictionary,
                &graph,
                &entries,
                model,
                continuations,
                input.len(),
                SentenceMode::AlongsideWords(&candidates[..full_count]),
            );
            // Keep the full matches and leading segmented choices in their existing slots.
            let remaining_at = (full_count + 2).min(candidates.len());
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
    if input.ends_with('\'') || !dictionary.system.uses_full_pinyin(layout) {
        return candidates;
    }
    // Try a clean word prefix before treating the last letters as a typo.
    if let Some(completed_graph) = dictionary.syllables().tail_completion_graph(input, &graph) {
        let matches = dictionary.lookup(&completed_graph, 0);
        let mut completed = ordered_candidates(
            matches
                .into_iter()
                .filter(|word| word.end == input.len())
                .map(|word| (MatchKind::Fuzzy, word)),
            dictionary.system.sort_order(),
        );
        if !completed.is_empty() {
            if let Some(continuations) = continuations {
                rank_by_context(&mut completed, continuations);
            }
            completed.append(&mut candidates);
            return completed;
        }
    }

    let Some(graph) = dictionary.syllables().correction_graph(input, &graph) else {
        return candidates;
    };
    let target = graph.len() - 1;
    let entries = dictionary.lookup(&graph, 0);
    let matches = entries
        .iter()
        .filter(|word| word.end == target)
        .map(|&word| {
            (
                MatchKind::Correction,
                PhraseMatch {
                    end: input.len(),
                    ..word
                },
            )
        });
    let mut corrected = ordered_candidates(matches, dictionary.system.sort_order());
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

pub(crate) fn translate_direct(
    dictionary: PinyinLexicon<'_>,
    input: &str,
    layout: PinyinLayout,
    codes: &AuxiliaryCodes,
    model: Option<&BigramModel>,
    previous_word: Option<&str>,
) -> Vec<Candidate> {
    let Some(graph) = dictionary.syllables().direct_graph(input, layout, codes) else {
        return Vec::new();
    };
    let entries = dictionary.lookup_direct(&graph, 0);
    let matches = entries
        .iter()
        .map(|&word| (dictionary_match_kind(word, input.len()), word));
    let mut candidates = ordered_candidates(matches, dictionary.system.sort_order());
    let full_count =
        candidates.partition_point(|candidate| candidate.input_range.end == input.len());
    let continuations = model.and_then(|model| model.after(previous_word?));
    if let Some(continuations) = continuations {
        let personal = dictionary.personal_exact_count(&candidates[..full_count]);
        rank_by_context(&mut candidates[personal..full_count], continuations);
    }
    let sentences = sentence::compose_with_lookup(
        dictionary.system.sentence_weight_normalizer(),
        input.len(),
        &entries,
        model,
        continuations,
        input.len(),
        SentenceMode::AlongsideWords(&candidates[..full_count]),
        |start| dictionary.lookup_direct(&graph, start),
    );
    if full_count == 0 {
        insert_sentences(&mut candidates, sentences);
    } else {
        let slot = (full_count + 2).min(candidates.len());
        candidates.splice(slot..slot, sentences);
    }
    candidates
}

pub(crate) fn insert_phrase_extensions(
    dictionary: &PinyinDictionary,
    input: &str,
    candidates: &mut Vec<Candidate>,
) {
    let end = input.len();
    let Some(first) = candidates.first().filter(|candidate| {
        candidate.input_range == (0..end)
            && matches!(
                candidate.match_kind,
                MatchKind::Exact | MatchKind::Correction
            )
            && candidate.code.contains(' ')
            && !input.ends_with('\'')
    }) else {
        return;
    };
    let entries = dictionary.phrase_extensions(&first.text, &first.code);
    if entries.is_empty() {
        return;
    }
    let full_texts: HashSet<_> = candidates
        .iter()
        .filter(|candidate| candidate.input_range == (0..end))
        .map(|candidate| candidate.text.as_ref())
        .collect();
    let matches = entries
        .into_iter()
        .filter(|entry| !full_texts.contains(entry.text()))
        .map(|entry| {
            (
                MatchKind::Completion,
                PhraseMatch {
                    end,
                    entry,
                    quality: SpellingQuality::default(),
                    personal: false,
                },
            )
        });
    let extensions: Vec<_> = ranked_candidates(matches, dictionary.sort_order())
        .take(PHRASE_EXTENSION_LIMIT)
        .collect();
    let slot = candidates
        .iter()
        .take_while(|candidate| candidate.input_range.end == end)
        .count();
    candidates.splice(slot..slot, extensions);
}

pub(crate) fn merge_direct(
    candidates: &mut Vec<Candidate>,
    direct: Vec<Candidate>,
    input_len: usize,
) {
    if direct.is_empty() {
        return;
    }
    let mut seen: HashSet<_> = candidates
        .iter()
        .filter(|candidate| candidate.match_kind != MatchKind::Literal)
        .map(|candidate| (candidate.text.clone(), candidate.input_range.end))
        .collect();
    let mut full = Vec::new();
    let mut partial = Vec::new();
    for candidate in direct {
        if seen.insert((candidate.text.clone(), candidate.input_range.end)) {
            if candidate.input_range.end == input_len {
                full.push(candidate);
            } else {
                partial.push(candidate);
            }
        }
    }
    if !full.is_empty() {
        candidates.retain(|candidate| candidate.match_kind != MatchKind::Literal);
        let slot = usize::from(candidates.first().is_some_and(|candidate| {
            candidate.input_range.end == input_len
                && matches!(candidate.match_kind, MatchKind::Exact | MatchKind::Sentence)
        }));
        candidates.splice(slot..slot, full);
    }
    candidates.extend(partial);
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
    dictionary: PinyinLexicon<'_>,
    input: &str,
    layout: PinyinLayout,
    model: Option<&BigramModel>,
    previous_word: Option<&str>,
    candidates: &mut Vec<Candidate>,
) {
    let covers_input = |candidate: &&Candidate| candidate.input_range.end == input.len();
    let full = candidates.iter().filter(covers_input);
    if input.is_empty()
        || full.clone().any(|candidate| {
            matches!(
                candidate.match_kind,
                MatchKind::Exact
                    | MatchKind::Sentence
                    | MatchKind::EnglishExact
                    | MatchKind::Shortcut
                    | MatchKind::ShortcutCategory
                    | MatchKind::FuzzySpelling
                    | MatchKind::Abbreviation
            )
        })
    {
        return;
    }
    let has_full = full.count() != 0;
    let mut partial = Vec::new();
    if !input.ends_with('\'') {
        let graph = dictionary.syllables().graph(input, layout, true);
        let entries = dictionary.lookup(&graph, 0);
        let mut fuzzy = ordered_candidates(
            entries
                .iter()
                .filter(|word| word.end == input.len())
                .map(|&word| (fallback_match_kind(word), word)),
            dictionary.system.sort_order(),
        );
        let continuations = model.and_then(|model| model.after(previous_word?));
        if !has_full
            && fuzzy.is_empty()
            && graph.iter().flatten().any(|edge| edge.end == input.len())
        {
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
                    .map(|word| (fallback_match_kind(word), word)),
                dictionary.system.sort_order(),
            );
        }
        if has_full {
            let full_text: HashSet<_> = candidates
                .iter()
                .filter(covers_input)
                .map(|word| word.text.as_ref())
                .collect();
            fuzzy.retain(|word| !full_text.contains(word.text.as_ref()));
        }
        let index = if layout == PinyinLayout::Full
            && fuzzy
                .first()
                .is_some_and(|word| dictionary.contains_personal(word))
        {
            0
        } else if has_full {
            candidates
                .iter()
                .rposition(|word| word.input_range.end == input.len())
                .map_or(0, |index| index + 1)
        } else {
            // Keep Space on the existing partial match when the normal lookup found one.
            candidates.len().min(1)
        };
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

fn fallback_match_kind(word: PhraseMatch<'_>) -> MatchKind {
    if word.quality.corrections != 0 {
        MatchKind::Correction
    } else {
        MatchKind::Fuzzy
    }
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
