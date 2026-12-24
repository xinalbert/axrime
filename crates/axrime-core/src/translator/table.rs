use std::collections::HashSet;

use crate::dict::{EntryRef, PhraseMatch};
use crate::{Candidate, GermanDictionary, JapaneseDictionary, MatchKind, TableDictionary};

use super::ordered_candidates;

pub(crate) fn translate(dictionary: &TableDictionary, input: &str) -> Vec<Candidate> {
    if input.is_empty() {
        return Vec::new();
    }

    translate_matches(dictionary, input, dictionary.prefix_matches(input))
}

pub(super) fn translate_matches<'a>(
    dictionary: &TableDictionary,
    input: &str,
    entries: impl Iterator<Item = &'a crate::dict::Entry>,
) -> Vec<Candidate> {
    rank_matches(dictionary, input, input.len(), entries)
}

pub(crate) fn translate_german(dictionary: &GermanDictionary, input: &str) -> Vec<Candidate> {
    if input.is_empty() {
        return Vec::new();
    }
    let code = input.to_lowercase();
    let table = &dictionary.0;
    rank_matches(table, &code, input.len(), table.prefix_matches(&code))
}

pub(crate) fn translate_japanese(
    dictionary: &JapaneseDictionary,
    reading: &str,
    raw_len: usize,
) -> Vec<Candidate> {
    let table = &dictionary.0;
    let entries = table
        .prefix_matches(reading)
        .take_while(|entry| entry.code.as_ref() == reading);
    rank_matches(table, reading, raw_len, entries)
}

fn rank_matches<'a>(
    dictionary: &TableDictionary,
    input: &str,
    raw_len: usize,
    entries: impl Iterator<Item = &'a crate::dict::Entry>,
) -> Vec<Candidate> {
    let matches = entries.map(|entry| {
        let kind = if entry.code.as_ref() == input {
            MatchKind::Exact
        } else {
            MatchKind::Completion
        };
        (
            kind,
            PhraseMatch {
                end: raw_len,
                entry: EntryRef::Heap(entry),
                quality: Default::default(),
                personal: false,
            },
        )
    });
    ordered_candidates(matches, dictionary.sort_order())
}

pub(crate) fn merge_wubi(dictionary: &TableDictionary, input: &str, phonetic: &mut Vec<Candidate>) {
    if input.is_empty() || input.len() > 4 || !input.bytes().all(|key| key.is_ascii_lowercase()) {
        return;
    }
    let matches = dictionary
        .prefix_matches(input)
        .filter(|entry| entry.code.len() <= 4);
    let mut shape = translate_matches(dictionary, input, matches);
    if shape.is_empty() {
        return;
    }
    let exact_count = shape.partition_point(|candidate| candidate.match_kind == MatchKind::Exact);
    for candidate in &mut shape {
        candidate.match_kind = if candidate.match_kind == MatchKind::Exact {
            MatchKind::ShapeExact
        } else {
            MatchKind::ShapeCompletion
        };
    }
    let completions = shape.split_off(exact_count);
    let mut seen = HashSet::new();
    *phonetic = shape
        .into_iter()
        .chain(
            std::mem::take(phonetic)
                .into_iter()
                .filter(|candidate| candidate.match_kind != MatchKind::Literal),
        )
        .chain(completions)
        .filter(|candidate| seen.insert((candidate.text.clone(), candidate.input_range.end)))
        .collect();
}
