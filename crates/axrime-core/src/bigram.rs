use std::collections::HashMap;
use std::fmt;

pub(crate) type Continuations = HashMap<Box<str>, u64>;

/// Counts of adjacent word pairs used to rank full-pinyin candidates.
#[derive(Debug)]
pub struct BigramModel {
    counts: HashMap<Box<str>, Continuations>,
}

#[derive(Debug)]
pub struct BigramFormatError {
    pub line: usize,
    message: &'static str,
}

impl fmt::Display for BigramFormatError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for BigramFormatError {}

impl BigramModel {
    /// Read UTF-8 TSV with a `previous`, `next`, `count` header and positive counts.
    pub fn parse(source: &str) -> Result<Self, BigramFormatError> {
        let mut lines = source.lines();
        if lines.next() != Some("previous\tnext\tcount") {
            return Err(BigramFormatError {
                line: 1,
                message: "expected TSV header previous, next, count",
            });
        }
        let mut counts = HashMap::<Box<str>, Continuations>::new();
        for (index, row) in lines.enumerate() {
            let error = |message| BigramFormatError {
                line: index + 2,
                message,
            };
            let mut columns = row.split('\t');
            let (Some(previous), Some(next), Some(count), None) = (
                columns.next(),
                columns.next(),
                columns.next(),
                columns.next(),
            ) else {
                return Err(error("expected three TSV fields"));
            };
            if [previous, next]
                .iter()
                .any(|word| word.is_empty() || *word != word.trim())
            {
                return Err(error(
                    "expected nonempty words without surrounding whitespace",
                ));
            }
            let count = count
                .parse::<u64>()
                .ok()
                .filter(|&count| count > 0)
                .ok_or_else(|| error("count must be a positive integer"))?;
            if counts
                .entry(previous.into())
                .or_default()
                .insert(next.into(), count)
                .is_some()
            {
                return Err(error("duplicate bigram"));
            }
        }
        Ok(Self { counts })
    }

    pub(crate) fn after(&self, previous: &str) -> Option<&Continuations> {
        self.counts.get(previous)
    }
}
