use std::ops::Range;

use crate::spelling::{Edge, SpellingQuality, SyllableId, SyllableIndex};
use crate::{PinyinLayout, SpellingAlgebra};

use super::{DictionaryError, Entry, PhraseMatch, SortOrder, source};

#[derive(Debug, Default)]
struct PhraseNode {
    edges: Range<usize>,
    entries: Range<usize>,
}

#[derive(Debug)]
struct PhraseEdge {
    syllable: SyllableId,
    target: usize,
}

struct PendingNode {
    node: usize,
    entries: Range<usize>,
    prefix_len: usize,
}

fn build_phrases(entries: &[Entry]) -> (SyllableIndex, Vec<PhraseNode>, Vec<PhraseEdge>) {
    let mut syllables = SyllableIndex::default();
    let mut nodes = vec![PhraseNode::default()];
    let mut edges = Vec::<PhraseEdge>::new();
    let mut pending = vec![PendingNode {
        node: 0,
        entries: 0..entries.len(),
        prefix_len: 0,
    }];

    while let Some(PendingNode {
        node,
        entries: range,
        prefix_len,
    }) = pending.pop()
    {
        // Sorted codes put the exact phrase first, then the groups for each next syllable.
        let matched =
            entries[range.clone()].partition_point(|entry| entry.code.len() == prefix_len);
        let edge_start = edges.len();
        let mut group_start = range.start + matched;
        while group_start < range.end {
            let suffix_start = prefix_len + usize::from(prefix_len != 0);
            let suffix = &entries[group_start].code[suffix_start..];
            let syllable = suffix.split(' ').next().expect("valid dictionary code");
            let group_end = group_start
                + entries[group_start..range.end].partition_point(|entry| {
                    let suffix = &entry.code[suffix_start..];
                    // A byte prefix alone would put syllables such as an and ang together.
                    suffix
                        .strip_prefix(syllable)
                        .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
                });
            let target = nodes.len();
            nodes.push(PhraseNode::default());
            pending.push(PendingNode {
                node: target,
                entries: group_start..group_end,
                prefix_len: suffix_start + syllable.len(),
            });
            edges.push(PhraseEdge {
                syllable: syllables.intern(syllable),
                target,
            });
            group_start = group_end;
        }
        edges[edge_start..].sort_unstable_by_key(|edge| edge.syllable);
        nodes[node] = PhraseNode {
            edges: edge_start..edges.len(),
            entries: range.start..range.start + matched,
        };
    }
    (syllables, nodes, edges)
}

/// Full-pinyin dictionary indexed by sequences of syllables.
#[derive(Debug)]
pub struct PinyinDictionary {
    source: source::DictionarySource,
    sentence_weight_normalizer: f64,
    syllables: SyllableIndex,
    phrases: Vec<PhraseNode>,
    edges: Vec<PhraseEdge>,
}

impl PinyinDictionary {
    /// Small default vocabulary for front ends without an installed dictionary.
    pub fn bundled() -> Result<Self, DictionaryError> {
        Self::parse(concat!(
            include_str!("../../tests/fixtures/mini_pinyin.dict.yaml"),
            include_str!("emoji_keywords.tsv"),
        ))
    }

    /// Codes contain lowercase syllables separated by single ASCII spaces.
    pub fn parse(source: &str) -> Result<Self, DictionaryError> {
        source::parse(source, validate_pinyin_code).map(Self::from_source)
    }

    /// Apply schema rules to the syllable index while retaining canonical dictionary codes.
    /// The built-in Flypy layout continues to use its own spelling rules.
    pub fn with_spelling_algebra(mut self, algebra: SpellingAlgebra) -> Self {
        self.syllables.apply_algebra(algebra);
        self
    }

    pub(crate) fn uses_full_pinyin(&self, layout: PinyinLayout) -> bool {
        layout == PinyinLayout::Full && self.syllables.algebra().is_none()
    }

    pub(crate) fn project_personal(&self, personal: Self) -> Self {
        if let Some(algebra) = self.syllables.algebra() {
            personal.with_spelling_algebra(algebra.clone())
        } else {
            personal
        }
    }

    /// Build the lookup index for a validated personal dictionary.
    pub fn from_personal(dictionary: &crate::PersonalDictionary) -> Option<Self> {
        if dictionary.entries().is_empty() {
            return None;
        }
        let entries = dictionary
            .entries()
            .iter()
            .enumerate()
            .map(|(source_index, entry)| Entry {
                text: entry.text.as_str().into(),
                code: entry.code.as_str().into(),
                weight: 0.0,
                source_index,
            })
            .collect();
        Some(Self::from_source(source::DictionarySource {
            name: "personal".into(),
            version: "1".into(),
            sort_order: SortOrder::Original,
            entries,
        }))
    }

    fn from_source(mut source: source::DictionarySource) -> Self {
        // Sum in source order so changing index layout does not change sentence scores.
        let max_weight = source
            .entries
            .iter()
            .map(|entry| entry.weight)
            .fold(1.0, f64::max);
        // Scale before summing so large finite weights cannot overflow the total.
        let scaled_total: f64 = source
            .entries
            .iter()
            .map(|entry| entry.weight.max(0.0) / max_weight + 1.0 / max_weight)
            .sum();
        let sentence_weight_normalizer = max_weight.ln() + scaled_total.max(1.0 / max_weight).ln();
        source.entries.sort_unstable_by(|left, right| {
            left.code
                .cmp(&right.code)
                .then_with(|| left.source_index.cmp(&right.source_index))
        });
        let (syllables, phrases, edges) = build_phrases(&source.entries);
        Self {
            source,
            sentence_weight_normalizer,
            syllables,
            phrases,
            edges,
        }
    }

    pub fn name(&self) -> &str {
        &self.source.name
    }

    pub fn version(&self) -> &str {
        &self.source.version
    }

    pub fn is_empty(&self) -> bool {
        self.source.entries.is_empty()
    }

    pub(crate) fn contains_phrase(&self, text: &str, code: &str) -> bool {
        let entries = &self.source.entries;
        let start = entries.partition_point(|entry| entry.code.as_ref() < code);
        entries[start..]
            .iter()
            .take_while(|entry| entry.code.as_ref() == code)
            .any(|entry| entry.text.as_ref() == text)
    }

    pub(crate) fn sort_order(&self) -> SortOrder {
        self.source.sort_order
    }

    pub(crate) fn sentence_weight_normalizer(&self) -> f64 {
        self.sentence_weight_normalizer
    }

    pub(crate) fn graph(&self, input: &str, layout: PinyinLayout) -> Vec<Vec<Edge>> {
        self.syllables.graph(input, layout, false)
    }

    pub(crate) fn fuzzy_graph(&self, input: &str, layout: PinyinLayout) -> Vec<Vec<Edge>> {
        self.syllables.graph(input, layout, true)
    }

    pub(crate) fn correction_graph(
        &self,
        input: &str,
        exact: &[Vec<Edge>],
    ) -> Option<Vec<Vec<Edge>>> {
        self.syllables.correction_graph(input, exact)
    }

    pub(crate) fn lookup(&self, edges: &[Vec<Edge>], start: usize) -> Vec<PhraseMatch<'_>> {
        let mut stack = vec![(start, 0, SpellingQuality::default())];
        let mut matches = Vec::new();
        while let Some((offset, node, quality)) = stack.pop() {
            let node = &self.phrases[node];
            matches.extend(
                self.source.entries[node.entries.clone()]
                    .iter()
                    .map(|entry| PhraseMatch {
                        end: offset,
                        entry,
                        quality,
                    }),
            );
            let outgoing = &self.edges[node.edges.clone()];
            for edge in &edges[offset] {
                if let Ok(index) =
                    outgoing.binary_search_by_key(&edge.syllable, |child| child.syllable)
                {
                    stack.push((
                        edge.end,
                        outgoing[index].target,
                        quality.combine(edge.quality),
                    ));
                }
            }
        }
        matches
    }
}

pub(crate) fn validate_pinyin_code(code: &str) -> Result<(), &'static str> {
    if code.split(' ').all(|syllable| {
        !syllable.is_empty() && syllable.bytes().all(|byte| byte.is_ascii_lowercase())
    }) {
        Ok(())
    } else {
        Err("pinyin code must contain lowercase syllables separated by single spaces")
    }
}
