use crate::{BigramModel, Candidate, MatchKind, PinyinDictionary};

use super::script;

const ENGLISH_TERMS: &[(&str, &str)] = &[
    ("javascript", "JavaScript"),
    ("typescript", "TypeScript"),
    ("python", "Python"),
    ("github", "GitHub"),
    ("docker", "Docker"),
    ("rust", "Rust"),
    ("git", "Git"),
];

pub(crate) fn translate(
    dictionary: &PinyinDictionary,
    input: &str,
    model: Option<&BigramModel>,
    previous_word: Option<&str>,
) -> Option<Candidate> {
    if input.ends_with('\'') {
        return None;
    }
    let mut term = next_term(input)?;
    let mut remaining = input;
    let mut words = Vec::new();
    let mut codes = Vec::new();
    let mut context = previous_word;
    let mut has_chinese = false;

    loop {
        let (start, code, text) = term;
        let pinyin = remaining[..start].trim_end_matches('\'');
        if !pinyin.is_empty() {
            let chinese = chinese_segment(pinyin, dictionary, model, context)?;
            words.push(chinese.text);
            codes.push(chinese.code);
            has_chinese = true;
        }
        words.push(text.into());
        codes.push(code.into());
        remaining = remaining[start + code.len()..].trim_start_matches('\'');
        context = None;
        let Some(next) = next_term(remaining) else {
            break;
        };
        term = next;
    }

    if !remaining.is_empty() {
        let chinese = chinese_segment(remaining, dictionary, model, None)?;
        words.push(chinese.text);
        codes.push(chinese.code);
        has_chinese = true;
    }
    has_chinese.then(|| Candidate {
        text: words.join(" ").into(),
        code: codes.join(" ").into(),
        input_range: 0..input.len(),
        match_kind: MatchKind::Sentence,
    })
}

fn next_term(input: &str) -> Option<(usize, &'static str, &'static str)> {
    ENGLISH_TERMS
        .iter()
        .filter_map(|&(code, text)| Some((input.find(code)?, code, text)))
        .min_by_key(|&(start, _, _)| start)
}

fn chinese_segment(
    pinyin: &str,
    dictionary: &PinyinDictionary,
    model: Option<&BigramModel>,
    previous_word: Option<&str>,
) -> Option<Candidate> {
    script::translate(dictionary, pinyin, model, previous_word)
        .into_iter()
        .find(|word| {
            word.input_range.end == pinyin.len()
                && matches!(word.match_kind, MatchKind::Exact | MatchKind::Sentence)
        })
}
