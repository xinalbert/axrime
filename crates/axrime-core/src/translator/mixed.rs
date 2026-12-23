use std::ops::Range;

use crate::{BigramModel, Candidate, MatchKind, PinyinDictionary, PinyinLayout};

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
    dictionary: &PinyinDictionary,
    input: &str,
    model: Option<&BigramModel>,
    previous_word: Option<&str>,
) -> Option<Candidate> {
    let mut term = next_term(input, dictionary)?;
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
        let Some(next) = next_term(remaining, dictionary) else {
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

fn next_term<'a>(input: &'a str, dictionary: &PinyinDictionary) -> Option<EnglishSegment<'a>> {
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
        .min_by_key(|term| term.range.start);

    // A pair of Pinyin separators can delimit a literal when the enclosed input
    // has no complete Chinese reading. Ordinary separated Pinyin keeps its meaning.
    let mut separators = input.match_indices('\'').map(|(index, _)| index);
    if let Some(mut opening) = separators.next() {
        for closing in separators {
            if known
                .as_ref()
                .is_some_and(|term| term.range.start <= opening)
            {
                break;
            }
            let code = &input[opening + 1..closing];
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
                .graph(code, PinyinLayout::Full)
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

fn chinese_segment(
    pinyin: &str,
    dictionary: &PinyinDictionary,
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
