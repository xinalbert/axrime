pub(crate) enum Punctuation {
    Literal(&'static str),
    SingleQuote,
    DoubleQuote,
}

impl Punctuation {
    pub(crate) fn from_key(key: char) -> Option<Self> {
        let literal = match key {
            ',' => "，",
            '.' => "。",
            '\\' => "、",
            ';' => "；",
            ':' => "：",
            '?' => "？",
            '!' => "！",
            '(' => "（",
            ')' => "）",
            '[' => "【",
            ']' => "】",
            '{' => "「",
            '}' => "」",
            '<' => "《",
            '>' => "》",
            '^' => "……",
            '_' => "——",
            '|' => "·",
            '\'' => return Some(Self::SingleQuote),
            '"' => return Some(Self::DoubleQuote),
            _ => return None,
        };
        Some(Self::Literal(literal))
    }
}

#[derive(Default)]
pub(crate) struct Quotes {
    single_open: bool,
    double_open: bool,
}

impl Quotes {
    pub(crate) fn insert(&mut self, punctuation: Punctuation) -> &'static str {
        match punctuation {
            Punctuation::Literal(text) => text,
            Punctuation::SingleQuote => alternate(&mut self.single_open, "‘", "’"),
            Punctuation::DoubleQuote => alternate(&mut self.double_open, "“", "”"),
        }
    }
}

fn alternate(open: &mut bool, left: &'static str, right: &'static str) -> &'static str {
    *open = !*open;
    if *open { left } else { right }
}
