use std::collections::HashMap;

use super::{Edge, PinyinLayout, SyllableId, double_pinyin, skip_separator};

#[derive(Debug, Default)]
pub(super) struct DoublePinyinIndex {
    exact: HashMap<Box<[u8]>, Vec<SyllableId>>,
    initials: HashMap<u8, Vec<SyllableId>>,
}

impl DoublePinyinIndex {
    pub(super) fn new(ids: &HashMap<String, SyllableId>, layout: PinyinLayout) -> Self {
        let mut index = Self::default();
        for (syllable, &id) in ids {
            if matches!(syllable.as_str(), "m" | "n" | "ng" | "hm" | "hng") {
                index
                    .exact
                    .entry(syllable.as_bytes().into())
                    .or_default()
                    .push(id);
                if syllable.len() > 1 {
                    index
                        .initials
                        .entry(syllable.as_bytes()[0])
                        .or_default()
                        .push(id);
                }
            } else if layout == PinyinLayout::Flypy {
                if let Some((code, alias)) = codes(syllable) {
                    index.insert(code, id);
                    if let Some(alias) = alias {
                        index
                            .exact
                            .entry(alias.as_slice().into())
                            .or_default()
                            .push(id);
                    }
                }
            } else {
                for code in double_pinyin::codes(layout, syllable) {
                    index.insert(code, id);
                }
            }
        }
        for entries in index.exact.values_mut().chain(index.initials.values_mut()) {
            entries.sort_unstable();
            entries.dedup();
        }
        index
    }

    fn insert(&mut self, code: [u8; 2], id: SyllableId) {
        self.exact
            .entry(code.as_slice().into())
            .or_default()
            .push(id);
        self.initials.entry(code[0]).or_default().push(id);
    }

    pub(super) fn exact_prefixes<'a>(
        &'a self,
        raw: &'a [u8],
    ) -> impl Iterator<Item = (usize, &'a [SyllableId])> + 'a {
        (1..=raw.len().min(3))
            .filter_map(move |end| self.exact.get(&raw[..end]).map(|ids| (end, ids.as_slice())))
    }

    pub(super) fn graph(&self, input: &str, complete: bool) -> Vec<Vec<Edge>> {
        let mut edges = vec![Vec::new(); input.len() + 1];
        let mut reachable = vec![false; edges.len()];
        reachable[0] = true;
        for start in 0..input.len() {
            if !reachable[start] {
                continue;
            }
            for (offset, &key) in input.as_bytes()[start..].iter().take(3).enumerate() {
                if !key.is_ascii_lowercase() && key != b';' {
                    break;
                }
                let syllable_end = start + offset + 1;
                let end = skip_separator(input, syllable_end);
                if let Some(ids) = self.exact.get(&input.as_bytes()[start..syllable_end]) {
                    reachable[end] = true;
                    edges[start].extend(ids.iter().map(|&syllable| Edge::new(end, syllable)));
                }
            }
            // A single unfinished key can complete a syllable at the end of the input.
            if complete
                && start + 1 == input.len()
                && let Some(ids) = self.initials.get(&input.as_bytes()[start])
            {
                let end = input.len();
                edges[start].extend(ids.iter().map(|&syllable| Edge::new(end, syllable)));
            }
        }
        edges
    }
}

fn codes(syllable: &str) -> Option<([u8; 2], Option<[u8; 2]>)> {
    // Zero-initial syllables use the vowel key as their first key. Common
    // two-letter spellings also accept the untransformed pair.
    let zero_initial = match syllable {
        "a" => (*b"aa", None),
        "o" => (*b"oo", None),
        "e" => (*b"ee", None),
        "ai" => (*b"ad", Some(*b"ai")),
        "ao" => (*b"ac", Some(*b"ao")),
        "an" => (*b"aj", Some(*b"an")),
        "ang" => (*b"ah", None),
        "ei" => (*b"ew", Some(*b"ei")),
        "en" => (*b"ef", Some(*b"en")),
        "eng" => (*b"eg", None),
        "er" => (*b"er", None),
        "ou" => (*b"oz", Some(*b"ou")),
        "ong" => (*b"os", None),
        _ => return consonant_codes(syllable),
    };
    Some(zero_initial)
}

fn consonant_codes(syllable: &str) -> Option<([u8; 2], Option<[u8; 2]>)> {
    let (initial, final_) = if let Some(rest) = syllable.strip_prefix("zh") {
        (b'v', rest)
    } else if let Some(rest) = syllable.strip_prefix("ch") {
        (b'i', rest)
    } else if let Some(rest) = syllable.strip_prefix("sh") {
        (b'u', rest)
    } else {
        let initial = *syllable.as_bytes().first()?;
        if !b"bpmfdtnlgkhjqxrzcswy".contains(&initial) {
            return None;
        }
        (initial, &syllable[1..])
    };
    let final_key = match final_ {
        "a" => b'a',
        "in" => b'b',
        "ao" => b'c',
        "ai" => b'd',
        "e" => b'e',
        "en" => b'f',
        "eng" => b'g',
        "ang" => b'h',
        "i" => b'i',
        "an" => b'j',
        "ing" | "uai" => b'k',
        "iang" | "uang" => b'l',
        "ian" => b'm',
        "iao" => b'n',
        "o" | "uo" => b'o',
        "ie" => b'p',
        "iu" => b'q',
        "uan" => b'r',
        "ong" | "iong" => b's',
        "ue" | "ve" => b't',
        "u" => b'u',
        "v" | "ui" => b'v',
        "ei" => b'w',
        "ia" | "ua" => b'x',
        "un" => b'y',
        "ou" => b'z',
        _ => return None,
    };
    let alias = (final_key == b'u' && b"jqxy".contains(&initial)).then_some([initial, b'v']);
    Some(([initial, final_key], alias))
}
