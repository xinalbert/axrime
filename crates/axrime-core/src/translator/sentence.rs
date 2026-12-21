use std::cmp::Ordering;
use std::collections::BTreeMap;

use crate::bigram::Continuations;
use crate::dict::Entry;
use crate::spelling::Edge;
use crate::{BigramModel, Candidate, MatchKind, PinyinDictionary};

#[derive(Clone, Copy)]
struct Step<'a> {
    start: usize,
    match_index: usize,
    entry: &'a Entry,
    previous_last_word: Option<&'a str>,
    score: f64,
    words: usize,
}

impl Step<'_> {
    fn compare(self, score: f64, other: Self, other_score: f64) -> Ordering {
        score
            .total_cmp(&other_score)
            .then_with(|| other.words.cmp(&self.words))
            .then_with(|| (other.start, other.match_index).cmp(&(self.start, self.match_index)))
    }
}

#[derive(Clone, Default)]
struct Frontier<'a> {
    // Paths without outgoing bigrams have the same future scores.
    fallback: Option<Step<'a>>,
    by_last_word: BTreeMap<&'a str, Step<'a>>,
}

impl<'a> Frontier<'a> {
    fn iter(&self) -> impl Iterator<Item = (Option<&'a str>, Step<'a>)> + '_ {
        self.fallback.into_iter().map(|step| (None, step)).chain(
            self.by_last_word
                .iter()
                .map(|(&word, &step)| (Some(word), step)),
        )
    }

    fn get(&self, last_word: Option<&str>) -> Option<Step<'a>> {
        match last_word {
            Some(word) => self.by_last_word.get(word).copied(),
            None => self.fallback,
        }
    }

    fn record(&mut self, last_word: Option<&'a str>, step: Step<'a>) {
        if let Some(word) = last_word {
            let current = self.by_last_word.entry(word).or_insert(step);
            if step.compare(step.score, *current, current.score).is_gt() {
                *current = step;
            }
        } else if self
            .fallback
            .is_none_or(|current| step.compare(step.score, current, current.score).is_gt())
        {
            self.fallback = Some(step);
        }
    }
}

pub(super) fn compose(
    dictionary: &PinyinDictionary,
    graph: &[Vec<Edge>],
    first_matches: &[(usize, &Entry)],
    model: Option<&BigramModel>,
    initial_continuations: Option<&Continuations>,
    raw_len: usize,
    match_kind: MatchKind,
) -> Option<Candidate> {
    let input_end = graph.len() - 1;
    let mut best = vec![Frontier::default(); graph.len()];
    for start in 0..input_end {
        let (past, future) = best.split_at_mut(start + 1);
        let prefixes = &past[start];
        let later_matches;
        if start > 0 && prefixes.fallback.is_none() && prefixes.by_last_word.is_empty() {
            continue;
        }
        let matches = if start == 0 {
            first_matches
        } else {
            later_matches = dictionary.lookup(graph, start);
            later_matches.as_slice()
        };

        for (match_index, &(end, entry)) in matches.iter().enumerate() {
            // Compress weight magnitudes while preserving their order and sign.
            let weight = entry.weight.abs().ln_1p().copysign(entry.weight);
            let (previous_last_word, score, words) = if start == 0 {
                (
                    None,
                    weight + transition_score(initial_continuations, &entry.text),
                    1,
                )
            } else {
                let (last_word, prefix, score) = prefixes
                    .iter()
                    .map(|(last_word, prefix)| {
                        let row = model.and_then(|model| model.after(last_word?));
                        let score = prefix.score + weight + transition_score(row, &entry.text);
                        (last_word, prefix, score)
                    })
                    .max_by(|(_, left, left_score), (_, right, right_score)| {
                        left.compare(*left_score, *right, *right_score)
                    })
                    .expect("reachable position has a prefix");
                (last_word, score, prefix.words + 1)
            };
            let next = Step {
                start,
                match_index,
                entry,
                previous_last_word,
                score,
                words,
            };
            let last_word =
                model.and_then(|model| model.after(&entry.text).map(|_| entry.text.as_ref()));
            future[end - start - 1].record(last_word, next);
        }
    }

    let (_, mut step) = best[input_end]
        .iter()
        .max_by(|(_, left), (_, right)| left.compare(left.score, *right, right.score))?;
    let mut entries = Vec::new();
    loop {
        entries.push(step.entry);
        if step.start == 0 {
            break;
        }
        step = best[step.start]
            .get(step.previous_last_word)
            .expect("a recorded step has a recorded prefix");
    }
    let mut text = String::new();
    let mut code = String::new();
    for entry in entries.into_iter().rev() {
        text.push_str(&entry.text);
        if !code.is_empty() {
            code.push(' ');
        }
        code.push_str(&entry.code);
    }
    Some(Candidate {
        text: text.into(),
        code: code.into(),
        input_range: 0..raw_len,
        match_kind,
    })
}

fn transition_score(row: Option<&Continuations>, next_word: &str) -> f64 {
    row.and_then(|row| row.get(next_word))
        .map_or(0.0, |&count| (count as f64).ln_1p())
}
