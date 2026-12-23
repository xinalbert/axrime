use std::ops::Range;

use crate::dict::PinyinLexicon;
use crate::{BigramModel, Candidate, EnglishDictionary, MatchKind, PinyinLayout};

use super::script;

const ENGLISH_TERMS: &[(&str, &str)] = &[
    ("javascript", "JavaScript"),
    ("typescript", "TypeScript"),
    ("chatgpt", "ChatGPT"),
    ("python", "Python"),
    ("github", "GitHub"),
    ("docker", "Docker"),
    ("openai", "OpenAI"),
    ("apple", "Apple"),
    ("codex", "Codex"),
    ("hello", "hello"),
    ("world", "world"),
    ("macos", "macOS"),
    ("code", "code"),
    ("rust", "Rust"),
    ("test", "test"),
    ("api", "API"),
    ("git", "Git"),
];

struct EnglishSegment<'a> {
    range: Range<usize>,
    code: &'a str,
    text: &'a str,
}

pub(crate) fn translate(
    dictionary: PinyinLexicon<'_>,
    english: Option<&EnglishDictionary>,
    input: &str,
    model: Option<&BigramModel>,
    previous_word: Option<&str>,
) -> Option<Candidate> {
    let mut term = next_term(input, dictionary, english)?;
    let mut remaining = input;
    let mut words = Vec::new();
    let mut codes = Vec::new();
    let mut context = previous_word;

    loop {
        let pinyin = remaining[..term.range.start].trim_matches('\'');
        if !pinyin.is_empty() {
            let chinese = chinese_segment(pinyin, dictionary, model, context)?;
            words.push(chinese.text);
            codes.push(chinese.code);
        }
        words.push(term.text.into());
        codes.push(term.code.into());
        remaining = &remaining[term.range.end..];
        context = None;
        let Some(next) = next_term(remaining, dictionary, english) else {
            break;
        };
        term = next;
    }

    let pinyin = remaining.trim_start_matches('\'');
    if !pinyin.is_empty() {
        let chinese = chinese_segment(pinyin, dictionary, model, None)?;
        words.push(chinese.text);
        codes.push(chinese.code);
    }
    Some(Candidate {
        text: words.join(" ").into(),
        code: codes.join(" ").into(),
        input_range: 0..input.len(),
        match_kind: MatchKind::Sentence,
    })
}

fn next_term<'a>(
    input: &'a str,
    dictionary: PinyinLexicon<'_>,
    english: Option<&'a EnglishDictionary>,
) -> Option<EnglishSegment<'a>> {
    let known = ENGLISH_TERMS
        .iter()
        .filter_map(|&(code, text)| {
            let start = input.find(code)?;
            Some(EnglishSegment {
                range: start..start + code.len(),
                code,
                text,
            })
        })
        .min_by_key(|term| (term.range.start, std::cmp::Reverse(term.code.len())));

    // A pair of Pinyin separators can delimit a literal when the enclosed input
    // has no complete Chinese reading. Ordinary separated Pinyin keeps its meaning.
    let mut separators = input.match_indices('\'').map(|(index, _)| index);
    if let Some(mut opening) = separators.next() {
        for closing in separators {
            let code = &input[opening + 1..closing];
            if known
                .as_ref()
                .is_some_and(|term| term.range.start <= opening)
            {
                break;
            }
            if let Some(entry) = english.and_then(|english| english.exact(code)) {
                return Some(EnglishSegment {
                    range: opening..closing + 1,
                    code,
                    text: &entry.text,
                });
            }
            if let Some(term) = &known
                && term.range == (opening + 1..closing)
            {
                return Some(EnglishSegment {
                    range: opening..closing + 1,
                    code,
                    text: term.text,
                });
            }
            let can_spell_pinyin = dictionary
                .syllables()
                .graph(code, PinyinLayout::Full, false)
                .iter()
                .any(|edges| edges.iter().any(|edge| edge.end == code.len()));
            if !code.is_empty() && !can_spell_pinyin {
                return Some(EnglishSegment {
                    range: opening..closing + 1,
                    code,
                    text: code,
                });
            }
            opening = closing;
        }
    }
    known
}

pub(crate) fn merge_english(
    english: &EnglishDictionary,
    input: &str,
    candidates: &mut Vec<Candidate>,
) {
    if input.is_empty() || !input.bytes().all(|key| key.is_ascii_lowercase()) {
        return;
    }
    let entries = english
        .0
        .prefix_matches(input)
        .filter(|entry| input.len() >= 2 || entry.code.as_ref() == input);
    let mut words = super::table::translate_matches(&english.0, input, entries);
    if words.is_empty() {
        return;
    }
    let exact_count = words.partition_point(|word| word.match_kind == MatchKind::Exact);
    let mut completions = words.split_off(exact_count);
    for word in &mut words {
        word.match_kind = MatchKind::EnglishExact;
    }
    for word in &mut completions {
        word.match_kind = MatchKind::EnglishCompletion;
    }
    let mut seen: std::collections::HashSet<_> = candidates
        .iter()
        .filter(|word| word.input_range.end == input.len())
        .map(|word| word.text.clone())
        .collect();
    words.retain(|word| seen.insert(word.text.clone()));
    completions.retain(|word| seen.insert(word.text.clone()));
    let exact_slot = candidates.partition_point(|word| word.match_kind == MatchKind::Exact);
    let completion_slot = if candidates.first().is_some_and(|word| {
        word.input_range.end == input.len()
            && matches!(
                word.match_kind,
                MatchKind::Exact | MatchKind::Sentence | MatchKind::Fuzzy
            )
    }) {
        1.max(exact_slot)
    } else {
        exact_slot
    };
    candidates.splice(completion_slot..completion_slot, completions);
    candidates.splice(exact_slot..exact_slot, words);
}

fn chinese_segment(
    pinyin: &str,
    dictionary: PinyinLexicon<'_>,
    model: Option<&BigramModel>,
    previous_word: Option<&str>,
) -> Option<Candidate> {
    script::translate(dictionary, pinyin, PinyinLayout::Full, model, previous_word)
        .into_iter()
        .find(|word| {
            word.input_range.end == pinyin.len()
                && matches!(word.match_kind, MatchKind::Exact | MatchKind::Sentence)
        })
}
