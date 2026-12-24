use std::collections::HashMap;
use std::sync::OnceLock;

use crate::translator::table;
use crate::{Candidate, JapaneseDictionary, MatchKind};

const ROMAJI: &str = include_str!("../data/japanese/romaji-hiragana.tsv");
const MAX_RULE_LEN: usize = 4;

struct Rule {
    kana: &'static str,
    carry: &'static str,
}

fn rules() -> &'static HashMap<&'static str, Rule> {
    static RULES: OnceLock<HashMap<&str, Rule>> = OnceLock::new();
    RULES.get_or_init(|| {
        ROMAJI
            .lines()
            .map(|line| {
                let mut fields = line.split('\t');
                let spelling = fields.next().unwrap();
                let kana = fields
                    .next()
                    .expect("bundled romaji rule has a kana column");
                let carry = fields.next().unwrap_or_default();
                debug_assert!(spelling.is_ascii() && spelling.len() <= MAX_RULE_LEN);
                debug_assert!(spelling.ends_with(carry) && carry.len() < spelling.len());
                (spelling, Rule { kana, carry })
            })
            .collect()
    })
}

pub(crate) fn accepts_key(ch: char) -> bool {
    ch.is_ascii_alphabetic() || matches!(ch, '\'' | '-' | '~' | '.' | ',' | '[' | ']' | '/')
}

pub(crate) fn reading(input: &str, finalize: bool) -> String {
    let rules = rules();
    let lower = input.to_ascii_lowercase();
    let mut output = String::with_capacity(input.len());
    let mut start = 0;
    while start < input.len() {
        let remaining = &lower[start..];
        if remaining == "n" && !finalize {
            output.push_str(&input[start..]);
            break;
        }
        // In konnichiha, the second n begins ni. A final nn explicitly spells ん.
        if remaining.starts_with("nn")
            && remaining
                .as_bytes()
                .get(2)
                .is_some_and(|key| b"aiueoy".contains(key))
        {
            output.push('ん');
            start += 1;
            continue;
        }
        let matched = (1..=remaining.len().min(MAX_RULE_LEN))
            .rev()
            .find_map(|len| rules.get(&remaining[..len]).map(|rule| (len, rule)));
        if let Some((len, rule)) = matched {
            output.push_str(rule.kana);
            start += len - rule.carry.len();
            if len == remaining.len() && !rule.carry.is_empty() {
                output.push_str(&input[start..]);
                break;
            }
        } else {
            output.push(char::from(input.as_bytes()[start]));
            start += 1;
        }
    }
    output
}

pub(crate) fn candidates(
    dictionary: Option<&JapaneseDictionary>,
    reading: &str,
    raw_len: usize,
) -> Vec<Candidate> {
    if reading.is_empty() || reading.bytes().any(|byte| byte.is_ascii()) {
        return Vec::new();
    }
    let mut candidates = dictionary.map_or_else(Vec::new, |dictionary| {
        table::translate_japanese(dictionary, reading, raw_len)
    });
    let katakana: String = reading
        .chars()
        .map(|ch| match ch {
            'ぁ'..='ゖ' | 'ゝ' | 'ゞ' => char::from_u32(ch as u32 + 0x60).unwrap(),
            _ => ch,
        })
        .collect();
    for text in [reading, &katakana] {
        if !candidates
            .iter()
            .any(|candidate| candidate.text.as_ref() == text)
        {
            candidates.push(Candidate {
                text: text.into(),
                code: reading.into(),
                input_range: 0..raw_len,
                match_kind: MatchKind::Exact,
            });
        }
    }
    candidates
}
