use std::collections::HashMap;

use super::{Edge, SyllableId};

const KEYS: &str = "1qaz2wsxedcrfv5tgbyhnujm8ik,9ol.0p;/-6347 ";
const SYMBOLS: &str =
    "ㄅㄆㄇㄈㄉㄊㄋㄌㄍㄎㄏㄐㄑㄒㄓㄔㄕㄖㄗㄘㄙㄧㄨㄩㄚㄛㄜㄝㄞㄟㄠㄡㄢㄣㄤㄥㄦˊˇˋ˙ˉ";

pub(crate) fn is_symbol(key: char) -> bool {
    key.is_ascii() && KEYS[..KEYS.len() - 5].contains(key)
}

pub(crate) fn tone(key: u8) -> Option<u8> {
    Some(match key {
        b' ' => b'1',
        b'6' => b'2',
        b'3' => b'3',
        b'4' => b'4',
        b'7' => b'5',
        _ => return None,
    })
}

pub(crate) fn append_display(output: &mut String, raw: &str) {
    for key in raw.chars() {
        if let Some(symbol) = KEYS.find(key).and_then(|index| SYMBOLS.chars().nth(index)) {
            output.push(symbol);
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct ZhuyinIndex {
    exact: HashMap<Box<[u8]>, Vec<SyllableId>>,
    prefixes: HashMap<Box<[u8]>, Vec<SyllableId>>,
}

impl ZhuyinIndex {
    pub(super) fn new(ids: &HashMap<String, SyllableId>) -> Self {
        let mut index = Self::default();
        for (syllable, &id) in ids {
            let Some(code) = code(syllable) else { continue };
            for end in 1..code.len() {
                index
                    .prefixes
                    .entry(code[..end].into())
                    .or_default()
                    .push(id);
            }
            index.exact.entry(code.into()).or_default().push(id);
        }
        for ids in index.exact.values_mut().chain(index.prefixes.values_mut()) {
            ids.sort_unstable();
        }
        index
    }

    pub(super) fn graph(&self, raw: &str, complete: bool) -> Vec<Vec<Edge>> {
        let raw = raw.as_bytes();
        let mut graph = vec![Vec::new(); raw.len() + 1];
        let mut reachable = vec![false; graph.len()];
        reachable[0] = true;
        for start in 0..raw.len() {
            if !reachable[start] {
                continue;
            }
            for end in start + 1..=(start + 3).min(raw.len()) {
                if tone(raw[end - 1]).is_some() {
                    break;
                }
                if let Some(ids) = self.exact.get(&raw[start..end]) {
                    let end = end + usize::from(raw.get(end).copied().and_then(tone).is_some());
                    reachable[end] = true;
                    graph[start].extend(ids.iter().map(|&id| Edge::new(end, id)));
                }
            }
            if complete && let Some(ids) = self.prefixes.get(&raw[start..]) {
                graph[start].extend(ids.iter().map(|&id| Edge::new(raw.len(), id)));
            }
        }
        graph
    }
}

pub(crate) fn code(syllable: &str) -> Option<Vec<u8>> {
    let glide = match syllable {
        "yi" => "u",
        "ya" => "u8",
        "yo" => "ui",
        "ye" => "u,",
        "yai" => "u9",
        "yao" => "ul",
        "you" => "u.",
        "yan" => "u0",
        "yin" => "up",
        "yang" => "u;",
        "ying" => "u/",
        "yong" => "m/",
        "yu" => "m",
        "yue" => "m,",
        "yuan" => "m0",
        "yun" => "mp",
        "wu" => "j",
        "wa" => "j8",
        "wo" => "ji",
        "wai" => "j9",
        "wei" => "jo",
        "wan" => "j0",
        "wen" => "jp",
        "wang" => "j;",
        "weng" => "j/",
        _ => "",
    };
    if !glide.is_empty() {
        return Some(glide.as_bytes().to_vec());
    }
    let mut code = Vec::with_capacity(3);
    let mut palatal = false;
    let mut apical = false;
    let final_ = if let Some((rest, key)) = syllable
        .strip_prefix("zh")
        .map(|rest| (rest, b'5'))
        .or_else(|| syllable.strip_prefix("ch").map(|rest| (rest, b't')))
        .or_else(|| syllable.strip_prefix("sh").map(|rest| (rest, b'g')))
    {
        code.push(key);
        apical = true;
        rest
    } else if let Some(initial) = syllable.bytes().next().filter(|&ch| ch != b'v')
        && let Some(index) = b"bpmfdtnlgkhjqxrzcs".iter().position(|&ch| ch == initial)
    {
        code.push(b"1qaz2wsxedcrfvbyhn"[index]);
        palatal = matches!(initial, b'j' | b'q' | b'x');
        apical = matches!(initial, b'r' | b'z' | b'c' | b's');
        &syllable[1..]
    } else {
        syllable
    };
    let final_ = match final_ {
        "a" => "8",
        "o" => "i",
        "e" => "k",
        "ê" => ",",
        "ai" => "9",
        "ei" => "o",
        "ao" => "l",
        "ou" => ".",
        "an" => "0",
        "en" => "p",
        "ang" => ";",
        "eng" => "/",
        "er" => "-",
        "i" if apical => "",
        "i" => "u",
        "ia" => "u8",
        "io" => "ui",
        "ie" => "u,",
        "iai" => "u9",
        "iao" => "ul",
        "iu" | "iou" => "u.",
        "ian" => "u0",
        "in" => "up",
        "iang" => "u;",
        "ing" => "u/",
        "u" if palatal => "m",
        "uan" if palatal => "m0",
        "un" if palatal => "mp",
        "u" => "j",
        "ua" => "j8",
        "uo" => "ji",
        "uai" => "j9",
        "ui" | "uei" => "jo",
        "uan" => "j0",
        "un" | "uen" => "jp",
        "uang" => "j;",
        "ong" | "ueng" => "j/",
        "v" | "ü" => "m",
        "ve" | "üe" | "ue" => "m,",
        "van" | "üan" => "m0",
        "vn" | "ün" => "mp",
        "iong" => "m/",
        _ => return None,
    };
    code.extend(final_.bytes());
    Some(code)
}
