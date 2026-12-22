use rust_decimal::Decimal;

use crate::{Candidate, MatchKind};

#[derive(Clone, Copy)]
pub(crate) enum Mode {
    Currency,
    Calculator,
    Unicode,
}

impl Mode {
    pub(crate) fn for_input(input: &str) -> Option<Self> {
        match input.as_bytes() {
            [b'v', b'=', ..] => Some(Self::Calculator),
            [b'u', b'+', ..] => Some(Self::Unicode),
            [b'v', b'0'..=b'9' | b'.' | b'-', ..] => Some(Self::Currency),
            _ => None,
        }
    }

    pub(crate) fn starts_with(input: &str, key: char) -> bool {
        matches!(
            (input, key),
            ("v", '0'..='9' | '.' | '-' | '=') | ("u", '+')
        )
    }

    pub(crate) fn accepts(self, key: char) -> bool {
        match self {
            Self::Currency => key.is_ascii_digit() || key == '.',
            Self::Calculator => {
                key.is_ascii_digit() || matches!(key, '.' | '+' | '-' | '*' | '/' | '%' | '(' | ')')
            }
            Self::Unicode => key.is_ascii_hexdigit(),
        }
    }

    pub(crate) fn translate(self, input: &str) -> Option<Candidate> {
        let text = match self {
            Self::Currency => currency(&input[1..])?,
            Self::Calculator => calculate(&input[2..])?,
            Self::Unicode => unicode(&input[2..])?,
        };
        Some(Candidate {
            text: text.into(),
            code: input.into(),
            input_range: 0..input.len(),
            match_kind: MatchKind::Utility,
        })
    }
}

fn unicode(value: &str) -> Option<String> {
    if value.len() > 6 {
        return None;
    }
    let scalar = char::from_u32(u32::from_str_radix(value, 16).ok()?)?;
    (!scalar.is_control()).then(|| scalar.to_string())
}

const DIGITS: [char; 10] = ['零', '壹', '贰', '叁', '肆', '伍', '陆', '柒', '捌', '玖'];

fn currency(value: &str) -> Option<String> {
    let negative = value.starts_with('-');
    let value = value.strip_prefix('-').unwrap_or(value);
    let (whole, tenth, hundredth) = match value.split_once('.') {
        Some((whole, fraction)) => match fraction.as_bytes() {
            [tenth @ b'0'..=b'9'] => (whole, tenth - b'0', 0),
            [tenth @ b'0'..=b'9', hundredth @ b'0'..=b'9'] => {
                (whole, tenth - b'0', hundredth - b'0')
            }
            _ => return None,
        },
        None if !value.is_empty() => (value, 0, 0),
        None => return None,
    };
    let whole = whole.trim_start_matches('0');
    if whole.len() > 16 {
        return None;
    }
    let whole: u64 = if whole.is_empty() {
        0
    } else {
        whole.parse().ok()?
    };
    let mut result = String::new();
    if negative && (whole > 0 || tenth > 0 || hundredth > 0) {
        result.push('负');
    }
    if whole > 0 || (tenth == 0 && hundredth == 0) {
        append_yuan(&mut result, whole);
        result.push('元');
    }
    if tenth > 0 {
        result.extend([DIGITS[tenth as usize], '角']);
    }
    if hundredth > 0 {
        if whole > 0 && tenth == 0 {
            result.push('零');
        }
        result.extend([DIGITS[hundredth as usize], '分']);
    } else {
        result.push('整');
    }
    Some(result)
}

fn append_yuan(result: &mut String, amount: u64) {
    if amount == 0 {
        result.push('零');
        return;
    }
    let mut started = false;
    let mut skipped_group = false;
    for (scale, unit) in ["", "万", "亿", "兆"].into_iter().enumerate().rev() {
        let group = amount / 10_000_u64.pow(scale as u32) % 10_000;
        if group == 0 {
            skipped_group = started;
            continue;
        }
        if started && (group < 1000 || skipped_group) {
            result.push('零');
        }
        append_yuan_group(result, group);
        result.push_str(unit);
        started = true;
        skipped_group = false;
    }
}

fn append_yuan_group(result: &mut String, group: u64) {
    let mut started = false;
    let mut skipped_digit = false;
    for (place, unit) in ["", "拾", "佰", "仟"].into_iter().enumerate().rev() {
        let digit = (group / 10_u64.pow(place as u32) % 10) as usize;
        if digit == 0 {
            skipped_digit = started;
            continue;
        }
        if skipped_digit {
            result.push('零');
        }
        result.push(DIGITS[digit]);
        result.push_str(unit);
        started = true;
        skipped_digit = false;
    }
}

fn calculate(input: &str) -> Option<String> {
    // Bound recursive parsing of nested parentheses and unary signs during each keystroke.
    if input.len() > 128 {
        return None;
    }
    let mut expression = input;
    let value = parse_expression(&mut expression, 0)?;
    expression.is_empty().then(|| value.normalize().to_string())
}

fn parse_expression(remaining: &mut &str, min_precedence: u8) -> Option<Decimal> {
    let mut left = parse_operand(remaining)?;
    while let Some(&operator) = remaining.as_bytes().first() {
        let precedence = match operator {
            b'+' | b'-' => 1,
            b'*' | b'/' | b'%' => 2,
            _ => break,
        };
        if precedence < min_precedence {
            break;
        }
        *remaining = &remaining[1..];
        let right = parse_expression(remaining, precedence + 1)?;
        left = match operator {
            b'+' => left.checked_add(right),
            b'-' => left.checked_sub(right),
            b'*' => left.checked_mul(right),
            b'/' => left.checked_div(right),
            b'%' => left.checked_rem(right),
            _ => unreachable!(),
        }?;
    }
    Some(left)
}

fn parse_operand(remaining: &mut &str) -> Option<Decimal> {
    if let Some(rest) = remaining.strip_prefix('(') {
        *remaining = rest;
        let value = parse_expression(remaining, 0)?;
        *remaining = remaining.strip_prefix(')')?;
        return Some(value);
    }
    if let Some(rest) = remaining.strip_prefix('+') {
        *remaining = rest;
        return parse_operand(remaining);
    }
    if let Some(rest) = remaining.strip_prefix('-') {
        *remaining = rest;
        return Some(-parse_operand(remaining)?);
    }
    let end = remaining
        .bytes()
        .take_while(|byte| byte.is_ascii_digit() || *byte == b'.')
        .count();
    let (number, rest) = remaining.split_at(end);
    *remaining = rest;
    Decimal::from_str_exact(number).ok()
}
