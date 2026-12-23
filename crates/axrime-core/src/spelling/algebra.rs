use std::collections::{BTreeMap, HashMap};
use std::fmt;

use regex::Regex;
use serde::Deserialize;

use super::{Edge, SpellingKind, SpellingQuality, SyllableId, letter_ends, skip_separator};

/// Ordered spelling rules read from the literal `speller.algebra` list of a Rime schema.
#[derive(Clone, Debug)]
pub struct SpellingAlgebra(Vec<Rule>);

#[derive(Debug)]
pub enum SpellingAlgebraError {
    Schema(serde_yaml_ng::Error),
    Rule { number: usize, reason: String },
}

impl fmt::Display for SpellingAlgebraError {
    fn fmt(&self, writer: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Schema(error) => write!(writer, "could not read speller.algebra: {error}"),
            Self::Rule { number, reason } => {
                write!(writer, "speller.algebra rule {number}: {reason}")
            }
        }
    }
}

impl std::error::Error for SpellingAlgebraError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Schema(error) => Some(error),
            Self::Rule { .. } => None,
        }
    }
}

#[derive(Deserialize)]
struct Schema {
    speller: Speller,
}

#[derive(Deserialize)]
struct Speller {
    algebra: Vec<String>,
}

impl SpellingAlgebra {
    pub fn from_schema_yaml(source: &str) -> Result<Self, SpellingAlgebraError> {
        let schema: Schema =
            serde_yaml_ng::from_str(source).map_err(SpellingAlgebraError::Schema)?;
        let rules = schema
            .speller
            .algebra
            .iter()
            .enumerate()
            .map(|(index, rule)| {
                Rule::parse(rule).map_err(|reason| SpellingAlgebraError::Rule {
                    number: index + 1,
                    reason,
                })
            });
        rules.collect::<Result<Vec<_>, _>>().map(Self)
    }

    fn project(&self, syllable: &str) -> BTreeMap<String, SpellingQuality> {
        let mut spellings = BTreeMap::from([(syllable.to_owned(), SpellingQuality::default())]);
        for rule in &self.0 {
            let mut next = BTreeMap::<String, SpellingQuality>::new();
            let mut record = |key: String, quality| {
                if !key.is_empty() {
                    next.entry(key)
                        .and_modify(|current| current.merge(quality))
                        .or_insert(quality);
                }
            };
            for (spelling, quality) in spellings {
                match rule {
                    Rule::Erase(pattern) if pattern.is_match(&spelling) => continue,
                    Rule::Erase(_) => (),
                    Rule::Translate(table) => {
                        record(
                            spelling
                                .chars()
                                .map(|ch| table.get(&ch).copied().unwrap_or(ch))
                                .collect(),
                            quality,
                        );
                        continue;
                    }
                    Rule::Replace(pattern, replacement) => {
                        record(
                            pattern
                                .replace_all(&spelling, replacement.as_str())
                                .into_owned(),
                            quality,
                        );
                        continue;
                    }
                    Rule::Derive(pattern, replacement, delta) => {
                        if let std::borrow::Cow::Owned(alias) =
                            pattern.replace_all(&spelling, replacement.as_str())
                            && alias != spelling
                        {
                            record(alias, quality.combine(*delta));
                        }
                    }
                }
                record(spelling, quality);
            }
            spellings = next;
        }
        spellings
    }
}

#[derive(Clone, Debug)]
enum Rule {
    Erase(Regex),
    Translate(HashMap<char, char>),
    Replace(Regex, String),
    Derive(Regex, String, SpellingQuality),
}

impl Rule {
    fn parse(rule: &str) -> Result<Self, String> {
        let delimiter = rule
            .chars()
            .find(|ch| !ch.is_ascii_lowercase())
            .ok_or("expected an operator followed by a delimiter")?;
        if !delimiter.is_ascii_punctuation() {
            return Err("expected a punctuation delimiter".into());
        }
        let mut fields: Vec<_> = rule.split(delimiter).collect();
        let required = if fields[0] == "erase" { 2 } else { 3 };
        if fields.len() > required && fields.last() == Some(&"") {
            fields.pop();
        }
        match fields.as_slice() {
            ["erase", pattern] if !pattern.is_empty() => Regex::new(&format!(r"\A(?:{pattern})\z"))
                .map(Self::Erase)
                .map_err(|error| error.to_string()),
            ["xform", pattern, replacement] if !pattern.is_empty() => {
                let pattern = Regex::new(pattern).map_err(|error| error.to_string())?;
                let replacement = capture_replacement(replacement, pattern.captures_len())?;
                Ok(Self::Replace(pattern, replacement))
            }
            ["derive", pattern, replacement] => {
                Self::alias(pattern, replacement, SpellingQuality::default())
            }
            ["fuzz", pattern, replacement] | ["derive", pattern, replacement, "fuzz"] => {
                Self::alias(
                    pattern,
                    replacement,
                    SpellingQuality {
                        kind: SpellingKind::Fuzzy,
                        penalties: 1,
                        ..SpellingQuality::default()
                    },
                )
            }
            ["abbrev", pattern, replacement] | ["derive", pattern, replacement, "abbrev"] => {
                Self::alias(
                    pattern,
                    replacement,
                    SpellingQuality {
                        kind: SpellingKind::Abbreviation,
                        penalties: 1,
                        ..SpellingQuality::default()
                    },
                )
            }
            ["derive", pattern, replacement, "correction"] => Self::alias(
                pattern,
                replacement,
                SpellingQuality {
                    corrections: 1,
                    ..SpellingQuality::default()
                },
            ),
            ["xlit", from, to]
                if !from.is_empty() && from.chars().count() == to.chars().count() =>
            {
                Ok(Self::Translate(from.chars().zip(to.chars()).collect()))
            }
            [
                "erase" | "xlit" | "xform" | "derive" | "fuzz" | "abbrev",
                ..,
            ] => Err("invalid operands or unsupported derive tag".into()),
            [operator, ..] => Err(format!("unsupported operator {operator:?}")),
            [] => Err("expected a spelling operator".into()),
        }
    }

    fn alias(pattern: &str, replacement: &str, quality: SpellingQuality) -> Result<Self, String> {
        if pattern.is_empty() {
            return Err("expected a spelling pattern".into());
        }
        let pattern = Regex::new(pattern).map_err(|error| error.to_string())?;
        let replacement = capture_replacement(replacement, pattern.captures_len())?;
        Ok(Self::Derive(pattern, replacement, quality))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spelling_algebra_reports_invalid_or_unsupported_rules_by_number() {
        for rule in [
            "abbrev//n/",
            "derive/^ni$/n/unknown/",
            "xform/[/$0/",
            "derive/^(ni)$/$2/",
            "xlit/abc/xy/",
        ] {
            let schema = format!("speller:\n  algebra:\n    - erase/ha/\n    - '{rule}'\n");
            let error = SpellingAlgebra::from_schema_yaml(&schema).unwrap_err();
            assert!(matches!(
                error,
                SpellingAlgebraError::Rule { number: 2, .. }
            ));
        }
        assert!(matches!(
            SpellingAlgebra::from_schema_yaml("speller: {__include: other:/speller}"),
            Err(SpellingAlgebraError::Schema(_))
        ));
    }

    #[test]
    fn transforms_all_matches_and_drops_empty_results() {
        let schema = r#"
speller:
  algebra:
    - derive|^a$|aaa|
    - xform|a|b|
    - xform|^b$||
"#;
        let algebra = SpellingAlgebra::from_schema_yaml(schema).unwrap();
        assert_eq!(
            algebra.project("a"),
            BTreeMap::from([("bbb".to_owned(), SpellingQuality::default())])
        );
    }

    #[test]
    fn aliases_keep_quality_through_later_rules_and_merge_with_a_stronger_path() {
        let schema = r#"
speller:
  algebra:
    - derive/^ni$/li/fuzz/
    - derive/^li$/l/abbrev/
    - xform/^l$/za/
    - fuzz/^li$/lo/
    - xlit/n/o/
    - derive/^oi$/li/
"#;
        let algebra = SpellingAlgebra::from_schema_yaml(schema).unwrap();
        let spellings = algebra.project("ni");
        assert_eq!(spellings["oi"], SpellingQuality::default());
        assert_eq!(spellings["li"], SpellingQuality::default());
        assert_eq!(spellings["za"].kind, SpellingKind::Abbreviation);
        assert_eq!(spellings["za"].penalties, 2);
        assert_eq!(spellings["lo"].penalties, 2);
        assert_eq!(spellings["lo"].kind, SpellingKind::Fuzzy);
    }

    #[test]
    fn correction_survives_transforms_and_merges_with_an_uncorrected_spelling() {
        let schema = r#"
speller:
  algebra:
    - derive/^ni$/in/correction/
    - derive/^in$/ni/
    - xform/^in$/inn/
    - derive/^ni$/li/correction/
    - fuzz/^ni$/li/
"#;
        let spellings = SpellingAlgebra::from_schema_yaml(schema)
            .unwrap()
            .project("ni");
        assert_eq!(spellings["ni"], SpellingQuality::default());
        assert_eq!(spellings["inn"].kind, SpellingKind::Normal);
        assert_eq!(spellings["inn"].corrections, 1);
        assert_eq!(spellings["inn"].adjusted_weight(100.0), 1.0);
        assert_eq!(spellings["li"].kind, SpellingKind::Fuzzy);
        assert_eq!(spellings["li"].corrections, 0);
    }
}

fn capture_replacement(replacement: &str, captures: usize) -> Result<String, String> {
    let mut result = String::new();
    let mut chars = replacement.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => return Err("replacement escapes are unsupported".into()),
            '$' if chars.next_if_eq(&'$').is_some() => result.push_str("$$"),
            '$' => {
                let digits: String =
                    std::iter::from_fn(|| chars.next_if(char::is_ascii_digit)).collect();
                if !digits.parse::<usize>().is_ok_and(|index| index < captures) {
                    return Err("expected a defined numeric capture such as $1".into());
                }
                // Braces prevent regex from interpreting an adjacent letter as part of the name.
                result.push_str(&format!("${{{digits}}}"));
            }
            _ => result.push(ch),
        }
    }
    Ok(result)
}

#[derive(Debug, Default)]
pub(super) struct AlgebraIndex {
    exact: HashMap<Box<str>, Vec<(SyllableId, SpellingQuality)>>,
    prefixes: HashMap<Box<str>, Vec<(SyllableId, SpellingQuality)>>,
    max_len: usize,
    has_abbreviation: bool,
}

impl AlgebraIndex {
    pub(super) fn new(syllables: &HashMap<String, SyllableId>, algebra: &SpellingAlgebra) -> Self {
        let mut index = Self::default();
        for (syllable, &id) in syllables {
            for (spelling, quality) in algebra.project(syllable) {
                if !spelling.bytes().all(|key| key.is_ascii_lowercase()) {
                    continue;
                }
                if quality.kind != SpellingKind::Abbreviation {
                    for end in 1..spelling.len() {
                        index
                            .prefixes
                            .entry(spelling[..end].into())
                            .or_default()
                            .push((id, quality));
                    }
                } else {
                    index.has_abbreviation = true;
                }
                index.max_len = index.max_len.max(spelling.len());
                index
                    .exact
                    .entry(spelling.into_boxed_str())
                    .or_default()
                    .push((id, quality));
            }
        }
        for entries in index.exact.values_mut() {
            entries.sort_unstable_by_key(|&(syllable, _)| syllable);
        }
        for entries in index.prefixes.values_mut() {
            entries.sort_unstable_by_key(|&(syllable, _)| syllable);
            entries.dedup_by(|current, previous| {
                if current.0 != previous.0 {
                    return false;
                }
                previous.1.merge(current.1);
                true
            });
        }
        index
    }

    pub(super) fn graph(&self, input: &str, complete: bool) -> Vec<Vec<Edge>> {
        let mut edges = vec![Vec::new(); input.len() + 1];
        let mut best_path = vec![None; edges.len()];
        best_path[0] = Some((false, SpellingKind::Normal));
        let mut farthest = 0;
        for start in 0..input.len() {
            let Some((corrected, prefix_kind)) = best_path[start] else {
                continue;
            };
            for spelling_end in letter_ends(input, start, self.max_len) {
                if let Some(ids) = self.exact.get(&input[start..spelling_end]) {
                    let end = skip_separator(input, spelling_end);
                    farthest = farthest.max(end);
                    for &(syllable, quality) in ids {
                        let path = (
                            corrected || quality.corrections != 0,
                            prefix_kind.max(quality.kind),
                        );
                        best_path[end] = Some(best_path[end].map_or(path, |other| path.min(other)));
                        edges[start].push(Edge {
                            end,
                            syllable,
                            quality,
                        });
                    }
                }
            }
        }
        // A complete normal or fuzzy path takes precedence over abbreviated paths.
        if self.has_abbreviation
            && best_path[farthest]
                .is_some_and(|(corrected, kind)| !corrected && kind != SpellingKind::Abbreviation)
        {
            for outgoing in &mut edges {
                outgoing.retain(|edge| {
                    edge.quality.kind != SpellingKind::Abbreviation || edge.quality.corrections != 0
                });
            }
        }
        if complete
            && farthest < input.len()
            && let Some(ids) = self.prefixes.get(&input[farthest..])
        {
            let end = input.len();
            edges[farthest].extend(ids.iter().map(|&(syllable, quality)| Edge {
                end,
                syllable,
                quality,
            }));
        }
        edges
    }
}
