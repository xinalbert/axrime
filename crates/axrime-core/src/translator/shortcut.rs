use std::sync::Arc;

use chinese_lunisolar_calendar::{LunisolarDate, SolarDate};
use jiff::{ZonedDateTime, civil::Date};

use crate::{Candidate, MatchKind};

const DATE_FORMATS: &[&str] = &[
    "%Y-%m-%d",
    "%Y/%m/%d",
    "%Y.%m.%d",
    "%Y%m%d",
    "%Y年%-m月%-d日",
];
const TIME_FORMATS: &[&str] = &["%H:%M:%S", "%H:%M", "%-H时%-M分%-S秒"];
const DATETIME_FORMATS: &[&str] = &["%Y-%m-%d %H:%M:%S", "%Y年%-m月%-d日 %-H时%-M分%-S秒"];
const WEEKDAYS: [&str; 7] = ["一", "二", "三", "四", "五", "六", "日"];

struct SymbolGroup {
    code: &'static str,
    label: &'static str,
    symbols: &'static [&'static str],
}

const SYMBOL_GROUPS: &[SymbolGroup] = &[
    SymbolGroup {
        code: "vsx",
        label: "数学",
        symbols: &[
            "±", "×", "÷", "≠", "≈", "≤", "≥", "√", "∞", "∑", "∫", "∂", "∈", "∩", "∪", "∅",
        ],
    },
    SymbolGroup {
        code: "vdw",
        label: "单位",
        symbols: &[
            "℃", "°C", "℉", "°F", "°", "‰", "㎡", "㎥", "㎞", "㎏", "μm", "μs", "kWh",
        ],
    },
    SymbolGroup {
        code: "vjt",
        label: "箭头",
        symbols: &["←", "↑", "→", "↓", "↔", "↕", "↖", "↗", "↘", "↙", "⇒", "⇔"],
    },
    SymbolGroup {
        code: "vhb",
        label: "货币",
        symbols: &["￥", "¥", "$", "€", "£", "¢", "₩", "₹", "₽", "฿", "₿"],
    },
    SymbolGroup {
        code: "vxl",
        label: "希腊小写",
        symbols: &[
            "α", "β", "γ", "δ", "ε", "ζ", "η", "θ", "ι", "κ", "λ", "μ", "ν", "ξ", "ο", "π", "ρ",
            "σ", "τ", "υ", "φ", "χ", "ψ", "ω",
        ],
    },
    SymbolGroup {
        code: "vxld",
        label: "希腊大写",
        symbols: &[
            "Α", "Β", "Γ", "Δ", "Ε", "Ζ", "Η", "Θ", "Ι", "Κ", "Λ", "Μ", "Ν", "Ξ", "Ο", "Π", "Ρ",
            "Σ", "Τ", "Υ", "Φ", "Χ", "Ψ", "Ω",
        ],
    },
    SymbolGroup {
        code: "vszq",
        label: "带圈数字",
        symbols: &[
            "①", "②", "③", "④", "⑤", "⑥", "⑦", "⑧", "⑨", "⑩", "⑪", "⑫", "⓪",
        ],
    },
    SymbolGroup {
        code: "vfh",
        label: "常用符号",
        symbols: &[
            "✓", "✗", "★", "☆", "●", "○", "■", "□", "※", "©", "®", "™", "§",
        ],
    },
];

pub(crate) fn insert(input: &str, candidates: &mut Vec<Candidate>) {
    insert_with_clock(input, candidates, ZonedDateTime::now);
}

fn insert_with_clock(
    input: &str,
    candidates: &mut Vec<Candidate>,
    now: impl FnOnce() -> ZonedDateTime,
) {
    let input_range = 0..input.len();
    if input == "vhelp" {
        candidates.splice(
            ..0,
            SYMBOL_GROUPS.iter().map(|group| Candidate {
                text: format!("{} {}", group.code, group.label).into(),
                code: group.code.into(),
                input_range: input_range.clone(),
                match_kind: MatchKind::ShortcutCategory,
            }),
        );
        return;
    }

    let (texts, index) = if let Some(texts) = date_and_time(input, now) {
        (texts, 0)
    } else {
        let Some(symbols) = symbols(input) else {
            return;
        };
        let mut texts: Vec<Arc<str>> = symbols.iter().map(|&symbol| symbol.into()).collect();
        let mut index = 0;
        if let Some(first) = candidates.first().filter(|candidate| {
            candidate.match_kind == MatchKind::Exact && candidate.input_range == input_range
        }) {
            if let Some(position) = texts.iter().position(|text| *text == first.text) {
                texts[..=position].rotate_right(1);
            } else {
                index = 1;
            }
        }
        (texts, index)
    };
    candidates.retain(|candidate| {
        candidate.input_range != input_range || !texts.contains(&candidate.text)
    });
    let code: Arc<str> = input.into();
    candidates.splice(
        index..index,
        texts.into_iter().map(|text| Candidate {
            text,
            code: Arc::clone(&code),
            input_range: input_range.clone(),
            match_kind: MatchKind::Shortcut,
        }),
    );
}

fn date_and_time(input: &str, now: impl FnOnce() -> ZonedDateTime) -> Option<Vec<Arc<str>>> {
    let formats = match input {
        "rq" => DATE_FORMATS,
        "sj" => TIME_FORMATS,
        "rqsj" | "dt" => DATETIME_FORMATS,
        "xq" => {
            let weekday = WEEKDAYS[now().weekday().to_monday_zero_offset() as usize];
            return Some(vec![
                format!("星期{weekday}").into(),
                format!("周{weekday}").into(),
            ]);
        }
        "ts" => return Some(vec![now().timestamp().as_second().to_string().into()]),
        "nl" => return lunar_date(now().date()).map(|text| vec![text.into()]),
        _ => return None,
    };
    let datetime = now().datetime();
    let mut texts: Vec<Arc<str>> = formats
        .iter()
        .map(|format| datetime.strftime(*format).to_string().into())
        .collect();
    if input == "rq" {
        let weekday = WEEKDAYS[datetime.weekday().to_monday_zero_offset() as usize];
        texts.push(format!("{} 星期{weekday}", datetime.strftime(DATE_FORMATS[4])).into());
    }
    Some(texts)
}

fn lunar_date(date: Date) -> Option<String> {
    let solar = SolarDate::from_ymd(
        date.year().try_into().ok()?,
        date.month() as u8,
        date.day() as u8,
    )
    .ok()?;
    let lunar = LunisolarDate::from_solar_date(solar).ok()?;
    Some(format!(
        "农历{}年{:#}{}",
        lunar.to_lunar_year(),
        lunar.to_lunar_month(),
        lunar.to_lunar_day()
    ))
}

fn symbols(input: &str) -> Option<&'static [&'static str]> {
    Some(match input {
        "alpha" => &["α", "Α"],
        "beta" => &["β", "Β"],
        "gamma" => &["γ", "Γ"],
        "delta" => &["δ", "Δ"],
        "epsilon" => &["ε", "Ε"],
        "zeta" => &["ζ", "Ζ"],
        "eta" => &["η", "Η"],
        "theta" => &["θ", "Θ"],
        "iota" => &["ι", "Ι"],
        "kappa" => &["κ", "Κ"],
        "lambda" => &["λ", "Λ"],
        "mu" => &["μ", "Μ"],
        "nu" => &["ν", "Ν"],
        "xi" => &["ξ", "Ξ"],
        "omicron" => &["ο", "Ο"],
        "pi" => &["π", "Π"],
        "rho" => &["ρ", "Ρ"],
        "sigma" => &["σ", "Σ"],
        "tau" => &["τ", "Τ"],
        "upsilon" => &["υ", "Υ"],
        "phi" => &["φ", "Φ"],
        "chi" => &["χ", "Χ"],
        "psi" => &["ψ", "Ψ"],
        "omega" => &["ω", "Ω"],
        "sheshidu" | "celsius" => &["℃", "°C"],
        "huashidu" | "fahrenheit" => &["℉", "°F"],
        "degree" => &["°"],
        "baifenbi" => &["%"],
        "qianfenbi" => &["‰"],
        "chenghao" => &["×"],
        "chuhao" => &["÷"],
        "zhengfu" => &["±"],
        "budengyu" => &["≠"],
        "xiaoyudengyu" => &["≤"],
        "dayudengyu" => &["≥"],
        "pingfanggen" => &["√"],
        "wuxian" => &["∞"],
        _ if input.starts_with('v') => {
            return SYMBOL_GROUPS
                .iter()
                .find(|group| group.code == input)
                .map(|group| group.symbols);
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lunar_shortcut_uses_local_date_and_marks_leap_months() {
        for (local, expected) in [
            (
                "2026-02-17T00:01:00+08:00[Asia/Shanghai]",
                "农历丙午年正月初一",
            ),
            (
                "2025-07-25T00:01:00+08:00[Asia/Shanghai]",
                "农历乙巳年闰六月初一",
            ),
        ] {
            let mut candidates = Vec::new();
            insert_with_clock("nl", &mut candidates, || local.parse().unwrap());
            assert_eq!(candidates[0].text.as_ref(), expected);
        }
    }

    #[test]
    fn date_and_time_formats_use_the_same_local_snapshot() {
        let midnight: ZonedDateTime = "2026-01-02T00:03:04+08:00[Asia/Shanghai]".parse().unwrap();
        let date_strings = [
            "2026-01-02",
            "2026/01/02",
            "2026.01.02",
            "20260102",
            "2026年1月2日",
            "2026年1月2日 星期五",
        ];
        let datetime = ["2026-01-02 00:03:04", "2026年1月2日 0时3分4秒"];
        for (input, expected) in [
            ("rq", date_strings.as_slice()),
            ("sj", &["00:03:04", "00:03", "0时3分4秒"]),
            ("rqsj", datetime.as_slice()),
            ("dt", datetime.as_slice()),
            ("xq", &["星期五", "周五"]),
            ("ts", &["1767283384"]),
        ] {
            let mut candidates = Vec::new();
            insert_with_clock(input, &mut candidates, || midnight.clone());
            let texts: Vec<_> = candidates.iter().map(|item| item.text.as_ref()).collect();
            assert_eq!(texts, expected, "{input}");
        }
    }

    #[test]
    fn only_exact_time_and_date_codes_read_the_clock() {
        let mut candidates = Vec::new();
        for input in ["", "r", "rqx", "r'q", "sjx", "beta"] {
            insert_with_clock(input, &mut candidates, || panic!("unexpected clock read"));
        }
        assert_eq!(candidates.len(), 2);
        assert_eq!(candidates[0].text.as_ref(), "β");
        assert_eq!(candidates[1].text.as_ref(), "Β");
    }
}
