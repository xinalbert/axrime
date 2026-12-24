use std::collections::HashMap;
use std::{fs, io, path::Path};

use crate::{Candidate, MatchKind};

/// Read-only mapping from candidate text to ordered emoji alternatives.
pub struct EmojiDictionary(HashMap<Box<str>, Vec<Box<str>>>);

impl EmojiDictionary {
    /// Load a UTF-8 TSV with a keyword and space-separated alternatives per row.
    pub fn load(path: &Path) -> io::Result<Self> {
        let source = fs::read_to_string(path)?;
        let mut keywords = HashMap::new();
        for (index, line) in source.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (keyword, alternatives) = line
                .split_once('\t')
                .filter(|(keyword, alternatives)| {
                    !keyword.is_empty() && !alternatives.contains('\t')
                })
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("expected keyword and alternatives on line {}", index + 1),
                    )
                })?;
            keywords.insert(
                keyword.into(),
                alternatives
                    .split_ascii_whitespace()
                    .map(Into::into)
                    .collect(),
            );
        }
        Ok(Self(keywords))
    }
}

pub(crate) fn insert(
    candidates: &mut Vec<Candidate>,
    input: &str,
    page_size: usize,
    dictionary: Option<&EmojiDictionary>,
    full_pinyin: bool,
) {
    let whole_input = 0..input.len();
    let Some((index, keyword, emoji)) =
        candidates
            .iter()
            .take(page_size)
            .enumerate()
            .find_map(|(index, candidate)| {
                if candidate.input_range != whole_input || !eligible(candidate, input, full_pinyin)
                {
                    return None;
                }
                let keyword = candidate.text.as_ref();
                let builtin = for_keyword(keyword);
                let installed = match builtin {
                    Some(_) => None,
                    None => Some(dictionary?.0.get(keyword)?),
                };
                let suggestions = builtin
                    .into_iter()
                    .flatten()
                    .copied()
                    .chain(installed.into_iter().flatten().map(Box::as_ref));
                Some((index, candidate, suggestions))
            })
    else {
        return;
    };

    let suggestions: Vec<_> = emoji
        .filter(|&emoji| {
            !candidates.iter().any(|candidate| {
                candidate.input_range == whole_input && candidate.text.as_ref() == emoji
            })
        })
        .take(2)
        .map(|emoji| Candidate {
            text: emoji.into(),
            code: keyword.code.clone(),
            input_range: whole_input.clone(),
            match_kind: MatchKind::Emoji,
        })
        .collect();
    candidates.splice(index + 1..index + 1, suggestions);
}

fn eligible(candidate: &Candidate, input: &str, full_pinyin: bool) -> bool {
    match candidate.match_kind {
        MatchKind::Exact
        | MatchKind::Sentence
        | MatchKind::EnglishExact
        | MatchKind::Abbreviation => true,
        MatchKind::Fuzzy if full_pinyin => {
            let initials = input.bytes().filter(|&byte| byte != b'\'');
            initials.clone().take(2).count() == 2
                && initials.eq(candidate
                    .code
                    .split_whitespace()
                    .filter_map(|syllable| syllable.as_bytes().first().copied()))
        }
        _ => false,
    }
}

fn for_keyword(text: &str) -> Option<&'static [&'static str]> {
    Some(match text {
        "大笑" | "爆笑" | "笑死" => &["🤣", "😂"],
        "开心" | "開心" | "高兴" | "高興" | "快乐" | "快樂" => &["😄", "😊"],
        "笑脸" | "笑臉" => &["😀", "😊"],
        "微笑" => &["🙂", "😊"],
        "悲伤" | "悲傷" | "伤心" | "傷心" | "难过" | "難過" => &["😢"],
        "大哭" | "哭泣" | "流泪" | "流淚" => &["😭", "😢"],
        "生气" | "生氣" | "愤怒" | "憤怒" => &["😡"],
        "太喜欢" | "太喜歡" => &["😍"],
        "爱心" | "愛心" | "比心" | "红心" | "紅心" => &["❤️"],
        "点赞" | "點讚" | "點贊" | "拇指" => &["👍"],
        "鼓掌" | "掌声" | "掌聲" => &["👏"],
        "庆祝" | "慶祝" | "恭喜" => &["🎉"],
        "生日快乐" | "生日快樂" | "蛋糕" => &["🎂", "🎉"],
        "猫咪" | "貓咪" | "小猫" | "小貓" => &["🐱"],
        "狗狗" | "小狗" => &["🐶"],
        "咖啡" => &["☕"],
        "时间" | "時間" | "时钟" | "時鐘" => &["🕒"],
        "面条" | "麵條" | "拉面" | "拉麵" => &["🍜"],
        "火箭" => &["🚀"],
        "火焰" => &["🔥"],
        "满分" | "滿分" => &["💯"],
        "睡觉" | "睡覺" | "困了" => &["😴"],
        "思考" | "想一想" => &["🤔"],
        "完成" | "对勾" | "對勾" => &["✅"],
        "谢谢" | "謝謝" | "感谢" | "感謝" => &["🙏"],
        "加油" => &["💪"],
        _ => return None,
    })
}
