use std::collections::HashMap;

use crate::spelling::zhuyin;
use crate::{Candidate, MatchKind};

/// Optional character pronunciations for ranking Daqian Zhuyin candidates.
///
/// Each TSV row has a character and space-separated pinyin readings with a tone
/// number from 1 to 5, such as `馬\tma3`. Unlisted readings remain eligible.
#[derive(Debug, Default)]
pub struct ZhuyinTones {
    readings: HashMap<(char, Box<str>), u8>,
}

impl ZhuyinTones {
    pub fn parse(source: &str) -> Result<Self, String> {
        let mut table = Self::default();
        for (index, line) in source.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let error = || format!("invalid Zhuyin tone table row {}", index + 1);
            let (text, readings) = line.split_once('\t').ok_or_else(error)?;
            let mut chars = text.chars();
            let ch = chars
                .next()
                .filter(|_| chars.next().is_none())
                .ok_or_else(error)?;
            for reading in readings.split_ascii_whitespace() {
                let (&tone, syllable) = reading.as_bytes().split_last().ok_or_else(error)?;
                let syllable = str::from_utf8(syllable).map_err(|_| error())?;
                if !matches!(tone, b'1'..=b'5') || zhuyin::code(syllable).is_none() {
                    return Err(error());
                }
                *table.readings.entry((ch, syllable.into())).or_default() |= 1 << (tone - b'1');
            }
        }
        Ok(table)
    }

    pub(crate) fn rank(&self, candidates: &mut [Candidate], raw: &str) {
        if !raw.bytes().any(|key| zhuyin::tone(key).is_some()) {
            return;
        }
        for group in candidates.chunk_by_mut(|left, right| {
            left.input_range == right.input_range && left.match_kind == right.match_kind
        }) {
            if matches!(
                group[0].match_kind,
                MatchKind::Exact | MatchKind::Partial | MatchKind::Sentence
            ) && group.len() > 1
            {
                group.sort_by_cached_key(|candidate| {
                    self.score(candidate, &raw[candidate.input_range.clone()])
                });
            }
        }
    }

    fn score(&self, candidate: &Candidate, raw: &str) -> usize {
        let syllables: Vec<_> = candidate.code.split_ascii_whitespace().collect();
        if syllables.len() != candidate.text.chars().count() {
            return raw
                .bytes()
                .filter(|&key| zhuyin::tone(key).is_some())
                .count();
        }
        let mut remaining = raw.as_bytes();
        let mut score = 0;
        for (ch, syllable) in candidate.text.chars().zip(syllables) {
            let Some(code) = zhuyin::code(syllable) else {
                break;
            };
            let Some(rest) = remaining.strip_prefix(code.as_slice()) else {
                break;
            };
            remaining = rest;
            if let Some(tone) = rest.first().copied().and_then(zhuyin::tone) {
                remaining = &rest[1..];
                score += match self.readings.get(&(ch, syllable.into())) {
                    Some(mask) if mask & (1 << (tone - b'1')) != 0 => 0,
                    None => 1,
                    Some(_) => 2,
                };
            }
        }
        score
            + remaining
                .iter()
                .filter(|&&key| zhuyin::tone(key).is_some())
                .count()
    }
}
