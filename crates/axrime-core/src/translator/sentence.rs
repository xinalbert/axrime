use std::cmp::Ordering;
use std::collections::{BTreeMap, HashSet};

use crate::bigram::Continuations;
use crate::dict::{EntryRef, PhraseMatch, PinyinLexicon};
use crate::spelling::Edge;
use crate::{BigramModel, Candidate, MatchKind};

const MAX_SENTENCES: usize = 5;

pub(super) enum SentenceMode<'a> {
    Ordinary,
    Corrected,
    Fuzzy,
    AlongsideWords(&'a [Candidate]),
}

#[derive(Default)]
struct Path {
    text: String,
    code: String,
    score: f64,
    words: usize,
    last_match: (usize, usize),
    corrected: bool,
}

impl Path {
    fn compare(&self, other: &Self) -> Ordering {
        self.score
            .total_cmp(&other.score)
            .then_with(|| other.words.cmp(&self.words))
            .then_with(|| other.last_match.cmp(&self.last_match))
    }
}

#[derive(Default)]
struct Frontier<'a> {
    // Paths without outgoing bigrams have the same future scores.
    fallback: Vec<Path>,
    by_last_word: BTreeMap<&'a str, Vec<Path>>,
}

impl<'a> Frontier<'a> {
    fn states(&self) -> impl Iterator<Item = (Option<&'a str>, &[Path])> {
        std::iter::once((None, self.fallback.as_slice())).chain(
            self.by_last_word
                .iter()
                .map(|(&word, paths)| (Some(word), paths.as_slice())),
        )
    }

    fn paths_for(&mut self, last_word: Option<&'a str>) -> &mut Vec<Path> {
        match last_word {
            Some(word) => self.by_last_word.entry(word).or_default(),
            None => &mut self.fallback,
        }
    }
}

pub(super) fn compose(
    dictionary: PinyinLexicon<'_>,
    graph: &[Vec<Edge>],
    first_matches: &[PhraseMatch<'_>],
    model: Option<&BigramModel>,
    initial_continuations: Option<&Continuations>,
    raw_len: usize,
    mode: SentenceMode<'_>,
) -> Vec<Candidate> {
    compose_with_lookup(
        dictionary.system.sentence_weight_normalizer(),
        graph.len() - 1,
        first_matches,
        model,
        initial_continuations,
        raw_len,
        mode,
        |start| dictionary.lookup(graph, start),
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn compose_with_lookup<'a>(
    normalizer: f64,
    input_end: usize,
    first_matches: &[PhraseMatch<'a>],
    model: Option<&BigramModel>,
    initial_continuations: Option<&Continuations>,
    raw_len: usize,
    mode: SentenceMode<'_>,
    lookup: impl Fn(usize) -> Vec<PhraseMatch<'a>>,
) -> Vec<Candidate> {
    let (match_kind, exact) = match mode {
        SentenceMode::Ordinary => (MatchKind::Sentence, &[][..]),
        SentenceMode::Corrected => (MatchKind::Correction, &[][..]),
        SentenceMode::Fuzzy => (MatchKind::Fuzzy, &[][..]),
        SentenceMode::AlongsideWords(exact) => (MatchKind::Sentence, exact),
    };
    let exact: HashSet<_> = exact
        .iter()
        .map(|candidate| candidate.text.as_ref())
        .collect();
    let mut completed_text = String::new();
    let mut frontiers: Vec<_> = (0..=input_end).map(|_| Frontier::default()).collect();
    frontiers[0].fallback.push(Path::default());
    for start in 0..input_end {
        let (past, future) = frontiers.split_at_mut(start + 1);
        let prefixes = &past[start];
        if prefixes.fallback.is_empty() && prefixes.by_last_word.is_empty() {
            continue;
        }
        let later_matches;
        let matches = if start == 0 {
            first_matches
        } else {
            later_matches = lookup(start);
            later_matches.as_slice()
        };
        for (
            match_index,
            &PhraseMatch {
                end,
                entry,
                quality,
                ..
            },
        ) in matches.iter().enumerate()
        {
            if start == 0 && end == input_end {
                continue;
            }
            let weight = entry.weight();
            let weight = weight.abs().ln_1p().copysign(weight) - normalizer - quality.log_penalty();
            let last_word = model.and_then(|model| model.after(entry.text()).map(|_| entry.text()));
            let paths = future[end - start - 1].paths_for(last_word);
            for (previous_word, prefixes) in prefixes.states() {
                let row = if start == 0 {
                    initial_continuations
                } else {
                    model.and_then(|model| model.after(previous_word?))
                };
                let transition = transition_score(row, entry.text());
                for prefix in prefixes {
                    let score = prefix.score + weight + transition;
                    // Prefixes are ranked and share this increment. Equal scores
                    // still need the word-count and match-order tie breakers.
                    if paths.len() == MAX_SENTENCES && score < paths[MAX_SENTENCES - 1].score {
                        break;
                    }
                    // Exclude full dictionary matches before pruning the composed paths.
                    if end == input_end && !exact.is_empty() {
                        completed_text.clear();
                        completed_text.push_str(&prefix.text);
                        completed_text.push_str(entry.text());
                        if exact.contains(completed_text.as_str()) {
                            continue;
                        }
                    }
                    let candidate = Path {
                        score,
                        words: prefix.words + 1,
                        last_match: (start, match_index),
                        corrected: prefix.corrected || quality.corrections != 0,
                        ..Path::default()
                    };
                    record(paths, candidate, prefix, entry);
                }
            }
        }
    }

    let final_frontier = &frontiers[input_end];
    let mut paths: Vec<_> = final_frontier
        .states()
        .flat_map(|(_, paths)| paths)
        .collect();
    paths.sort_by(|left, right| right.compare(left));
    let mut seen = HashSet::new();
    paths
        .into_iter()
        .filter(|path| seen.insert(path.text.as_str()))
        .take(MAX_SENTENCES)
        .map(|path| Candidate {
            text: path.text.as_str().into(),
            code: path.code.as_str().into(),
            input_range: 0..raw_len,
            match_kind: if path.corrected {
                MatchKind::Correction
            } else {
                match_kind
            },
        })
        .collect()
}

fn record(paths: &mut Vec<Path>, mut candidate: Path, prefix: &Path, entry: EntryRef<'_>) {
    if paths.len() == MAX_SENTENCES && !candidate.compare(&paths[paths.len() - 1]).is_gt() {
        return;
    }
    // Deduplicate before pruning so alternate segmentations do not take a slot.
    let displaced = if let Some(index) = paths
        .iter()
        .position(|path| path.text.strip_prefix(prefix.text.as_str()) == Some(entry.text()))
    {
        if !candidate.compare(&paths[index]).is_gt() {
            return;
        }
        Some(paths.remove(index))
    } else if paths.len() == MAX_SENTENCES {
        paths.pop()
    } else {
        None
    };
    if let Some(old) = displaced {
        candidate.text = old.text;
        candidate.code = old.code;
        candidate.text.clear();
        candidate.code.clear();
    }
    candidate
        .text
        .reserve(prefix.text.len() + entry.text().len());
    candidate.text.push_str(&prefix.text);
    candidate.text.push_str(entry.text());
    candidate
        .code
        .reserve(prefix.code.len() + 1 + entry.code().len());
    candidate.code.push_str(&prefix.code);
    if !candidate.code.is_empty() {
        candidate.code.push(' ');
    }
    candidate.code.push_str(entry.code());
    let index = paths.partition_point(|path| !path.compare(&candidate).is_lt());
    paths.insert(index, candidate);
    debug_assert!(paths.len() <= MAX_SENTENCES);
}

fn transition_score(row: Option<&Continuations>, next_word: &str) -> f64 {
    row.and_then(|row| row.get(next_word))
        .map_or(0.0, |&count| (count as f64).ln_1p())
}
