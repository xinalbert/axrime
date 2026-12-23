use crate::{Candidate, MatchKind};

pub(crate) fn insert(candidates: &mut Vec<Candidate>, input_len: usize, page_size: usize) {
    let whole_input = 0..input_len;
    let Some((index, keyword, emoji)) =
        candidates
            .iter()
            .take(page_size)
            .enumerate()
            .find_map(|(index, candidate)| {
                if candidate.input_range != whole_input
                    || !matches!(candidate.match_kind, MatchKind::Exact | MatchKind::Sentence)
                {
                    return None;
                }
                Some((index, candidate, for_keyword(&candidate.text)?))
            })
    else {
        return;
    };

    let suggestions: Vec<_> = emoji
        .iter()
        .filter(|&&emoji| {
            !candidates.iter().any(|candidate| {
                candidate.input_range == whole_input && candidate.text.as_ref() == emoji
            })
        })
        .map(|&emoji| Candidate {
            text: emoji.into(),
            code: keyword.code.clone(),
            input_range: whole_input.clone(),
            match_kind: MatchKind::Emoji,
        })
        .collect();
    candidates.splice(index + 1..index + 1, suggestions);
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
