use std::ops::Range;
use std::sync::Arc;

use crate::spelling::{DirectGraph, Edge, SpellingQuality, SyllableId, SyllableIndex};
use crate::{PinyinLayout, SpellingAlgebra};

use super::{DictionaryError, Entry, EntryRef, PhraseMatch, SortOrder, source};

mod batch;
pub(super) mod index;
pub(crate) mod lexicon;
pub use batch::PinyinImportReport;
pub(super) use batch::merge_tables;

#[derive(Clone, Debug, Default)]
struct PhraseNode {
    edges: Range<usize>,
    entries: Range<usize>,
}

#[derive(Clone, Copy, Debug)]
struct PhraseEdge {
    syllable: SyllableId,
    target: usize,
}

struct PendingNode {
    node: usize,
    entries: Range<usize>,
    prefix_len: usize,
}

fn build_phrases<S: AsRef<str>>(
    entries: &[Entry<S>],
) -> (SyllableIndex, Vec<PhraseNode>, Vec<PhraseEdge>) {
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
            entries[range.clone()].partition_point(|entry| entry.code.as_ref().len() == prefix_len);
        let edge_start = edges.len();
        let mut group_start = range.start + matched;
        while group_start < range.end {
            let suffix_start = prefix_len + usize::from(prefix_len != 0);
            let suffix = &entries[group_start].code.as_ref()[suffix_start..];
            let syllable = suffix.split(' ').next().expect("valid dictionary code");
            let group_end = group_start
                + entries[group_start..range.end].partition_point(|entry| {
                    let suffix = &entry.code.as_ref()[suffix_start..];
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

trait PhraseStorage<'a> {
    fn node(&self, index: usize) -> PhraseNode;
    fn child(&self, range: Range<usize>, syllable: SyllableId) -> Option<usize>;
    fn entries(&self, range: Range<usize>) -> impl Iterator<Item = EntryRef<'a>>;
    fn entries_from_code(&self, code: &str) -> impl Iterator<Item = EntryRef<'a>>;
}

#[derive(Debug)]
struct HeapIndex<S = Arc<str>> {
    entries: Vec<Entry<S>>,
    phrases: Vec<PhraseNode>,
    edges: Vec<PhraseEdge>,
}

fn sort_entries<S: AsRef<str>>(entries: &mut [Entry<S>]) {
    let compare = |left: &Entry<S>, right: &Entry<S>| {
        left.code
            .as_ref()
            .cmp(right.code.as_ref())
            .then_with(|| left.source_index.cmp(&right.source_index))
    };

    // Stable sorting can merge existing runs. Sample adjacent pairs across large
    // tables to avoid the merge cost for small or heavily shuffled inputs.
    if entries.len() >= 4096 {
        let pairs = entries.windows(2).step_by(64);
        let max_descents = pairs.len() / 16;
        let descents = pairs
            .filter(|pair| compare(&pair[0], &pair[1]).is_gt())
            .take(max_descents + 1)
            .count();
        if descents <= max_descents {
            entries.sort_by(compare);
            return;
        }
    }

    entries.sort_unstable_by(compare);
}

fn build_index<S: AsRef<str>>(mut entries: Vec<Entry<S>>) -> (HeapIndex<S>, SyllableIndex, f64) {
    // Sum in source order so changing index layout does not change sentence scores.
    let max_weight = entries.iter().map(|entry| entry.weight).fold(1.0, f64::max);
    // Scale before summing so large finite weights cannot overflow the total.
    let scaled_total: f64 = entries
        .iter()
        .map(|entry| entry.weight.max(0.0) / max_weight + 1.0 / max_weight)
        .sum();
    let normalizer = max_weight.ln() + scaled_total.max(1.0 / max_weight).ln();
    sort_entries(&mut entries);
    let (syllables, phrases, edges) = build_phrases(&entries);
    (
        HeapIndex {
            entries,
            phrases,
            edges,
        },
        syllables,
        normalizer,
    )
}

impl<'a> PhraseStorage<'a> for &'a HeapIndex {
    fn node(&self, index: usize) -> PhraseNode {
        self.phrases[index].clone()
    }

    fn child(&self, range: Range<usize>, syllable: SyllableId) -> Option<usize> {
        let outgoing = &self.edges[range];
        let index = outgoing
            .binary_search_by_key(&syllable, |edge| edge.syllable)
            .ok()?;
        Some(outgoing[index].target)
    }

    fn entries(&self, range: Range<usize>) -> impl Iterator<Item = EntryRef<'a>> {
        self.entries[range].iter().map(EntryRef::Heap)
    }

    fn entries_from_code(&self, code: &str) -> impl Iterator<Item = EntryRef<'a>> {
        let start = self
            .entries
            .partition_point(|entry| entry.code.as_ref() < code);
        self.entries(start..self.entries.len())
    }
}

#[derive(Debug)]
enum PhraseIndex {
    Heap(HeapIndex),
    Mapped(Box<index::Index>),
}

/// Full-pinyin dictionary indexed by sequences of syllables.
#[derive(Debug)]
pub struct PinyinDictionary {
    name: String,
    version: String,
    sort_order: SortOrder,
    sentence_weight_normalizer: f64,
    syllables: SyllableIndex,
    index: PhraseIndex,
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

    fn from_source(source: source::DictionarySource) -> Self {
        let (index, syllables, sentence_weight_normalizer) = build_index(source.entries);
        Self {
            name: source.name,
            version: source.version,
            sort_order: source.sort_order,
            sentence_weight_normalizer,
            syllables,
            index: PhraseIndex::Heap(index),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub fn is_empty(&self) -> bool {
        match &self.index {
            PhraseIndex::Heap(index) => index.entries.is_empty(),
            PhraseIndex::Mapped(index) => index.view().entries.is_empty(),
        }
    }

    pub(crate) fn contains_phrase(&self, text: &str, code: &str) -> bool {
        match &self.index {
            PhraseIndex::Heap(index) => contains_phrase(index, text, code),
            PhraseIndex::Mapped(index) => contains_phrase(index.view(), text, code),
        }
    }

    pub(crate) fn phrase_extensions(&self, text: &str, code: &str) -> Vec<EntryRef<'_>> {
        // Keep extensions at a syllable boundary, for example `an` must not match `ang`.
        let prefix = format!("{code} ");
        match &self.index {
            PhraseIndex::Heap(index) => phrase_extensions(index, text, &prefix),
            PhraseIndex::Mapped(index) => phrase_extensions(index.view(), text, &prefix),
        }
    }

    pub(crate) fn sort_order(&self) -> SortOrder {
        self.sort_order
    }

    pub(crate) fn sentence_weight_normalizer(&self) -> f64 {
        self.sentence_weight_normalizer
    }

    fn lookup_direct(
        &self,
        graph: &DirectGraph<'_>,
        start: usize,
        syllable_ids: Option<&[Option<SyllableId>]>,
    ) -> Vec<PhraseMatch<'_>> {
        match &self.index {
            PhraseIndex::Heap(index) => lookup_direct(index, graph, start, syllable_ids),
            PhraseIndex::Mapped(index) => lookup_direct(index.view(), graph, start, syllable_ids),
        }
    }

    fn lookup(
        &self,
        edges: &[Vec<Edge>],
        start: usize,
        syllable_ids: Option<&[Option<SyllableId>]>,
    ) -> Vec<PhraseMatch<'_>> {
        match &self.index {
            PhraseIndex::Heap(index) => lookup(index, edges, start, syllable_ids),
            PhraseIndex::Mapped(index) => lookup(index.view(), edges, start, syllable_ids),
        }
    }
}

fn contains_phrase<'a>(index: impl PhraseStorage<'a>, text: &str, code: &str) -> bool {
    index
        .entries_from_code(code)
        .take_while(|entry| entry.code() == code)
        .any(|entry| entry.text() == text)
}

fn phrase_extensions<'a>(
    index: impl PhraseStorage<'a>,
    text: &str,
    prefix: &str,
) -> Vec<EntryRef<'a>> {
    index
        .entries_from_code(prefix)
        .take_while(|entry| entry.code().starts_with(prefix))
        .filter(|entry| entry.text().len() > text.len() && entry.text().starts_with(text))
        .collect()
}

fn lookup<'a>(
    index: impl PhraseStorage<'a>,
    edges: &[Vec<Edge>],
    start: usize,
    syllable_ids: Option<&[Option<SyllableId>]>,
) -> Vec<PhraseMatch<'a>> {
    let mut stack = vec![(start, 0, SpellingQuality::default())];
    let mut matches = Vec::new();
    while let Some((offset, node, quality)) = stack.pop() {
        let node = index.node(node);
        matches.extend(index.entries(node.entries).map(|entry| PhraseMatch {
            end: offset,
            entry,
            quality,
            personal: syllable_ids.is_some(),
        }));
        for edge in &edges[offset] {
            if let Some(syllable) =
                syllable_ids.map_or(Some(edge.syllable), |ids| ids[edge.syllable])
                && let Some(child) = index.child(node.edges.clone(), syllable)
            {
                stack.push((edge.end, child, quality.combine(edge.quality)));
            }
        }
    }
    matches
}

#[derive(Clone, Copy)]
struct DirectPath {
    offset: usize,
    node: usize,
    depth: usize,
    constraint: Option<usize>,
    quality: SpellingQuality,
}

fn lookup_direct<'a>(
    index: impl PhraseStorage<'a>,
    graph: &DirectGraph<'_>,
    start: usize,
    syllable_ids: Option<&[Option<SyllableId>]>,
) -> Vec<PhraseMatch<'a>> {
    let mut stack = vec![DirectPath {
        offset: start,
        node: 0,
        depth: 0,
        constraint: None,
        quality: SpellingQuality::default(),
    }];
    let mut constraints = Vec::<(usize, &str, Option<usize>)>::new();
    let mut matches = Vec::new();
    while let Some(path) = stack.pop() {
        let node = index.node(path.node);
        for entry in index.entries(node.entries) {
            let mut constraint = path.constraint;
            let mut chars = entry.text().chars().rev();
            let mut remaining = path.depth;
            if constraint.is_some() && chars.clone().count() != remaining {
                continue;
            }
            let mut accepted = true;
            while let Some(i) = constraint {
                let (position, prefix, next) = constraints[i];
                let mut encoded = [0; 4];
                let ch = chars
                    .nth(remaining - position - 1)
                    .expect("verified character count");
                if !graph.codes.matches(ch.encode_utf8(&mut encoded), prefix) {
                    accepted = false;
                    break;
                }
                remaining = position;
                constraint = next;
            }
            if accepted {
                matches.push(PhraseMatch {
                    end: path.offset,
                    entry,
                    quality: path.quality,
                    personal: syllable_ids.is_some(),
                });
            }
        }
        for edge in &graph.edges[path.offset] {
            let id = edge.spelling.syllable;
            if let Some(syllable) = syllable_ids.map_or(Some(id), |ids| ids[id])
                && let Some(child) = index.child(node.edges.clone(), syllable)
            {
                let mut quality = path.quality.combine(edge.spelling.quality);
                let constraint = if let Some(prefix) = edge.prefix {
                    let id = constraints.len();
                    constraints.push((path.depth, prefix, path.constraint));
                    if prefix.len() == 1 {
                        quality.penalties = quality.penalties.saturating_add(1);
                    }
                    Some(id)
                } else {
                    path.constraint
                };
                stack.push(DirectPath {
                    offset: edge.spelling.end,
                    node: child,
                    depth: path.depth + 1,
                    constraint,
                    quality,
                });
            }
        }
    }
    matches
}

pub(crate) fn validate_pinyin_code(code: &str) -> Result<(), &'static str> {
    const ERROR: &str = "pinyin code must contain lowercase syllables separated by single spaces";
    let mut in_syllable = false;
    for byte in code.bytes() {
        if byte.is_ascii_lowercase() {
            in_syllable = true;
        } else if byte == b' ' && in_syllable {
            in_syllable = false;
        } else {
            return Err(ERROR);
        }
    }
    if in_syllable { Ok(()) } else { Err(ERROR) }
}

#[cfg(test)]
mod tests {
    use super::{Entry, sort_entries};

    #[test]
    fn sorting_large_tables_preserves_code_and_source_order() {
        let codes = ["an", "an guo", "ang", "ang ao", "ni"];
        let expected: Vec<_> = codes
            .into_iter()
            .flat_map(|code| (0..1024).map(move |source_index| (code, source_index)))
            .collect();
        let mut two_runs = expected.clone();
        two_runs.rotate_left(2049);
        let shuffled = (0..expected.len()).map(|i| expected[i * 127 % expected.len()]);

        let cases = [two_runs, shuffled.collect()];
        for keys in cases {
            let mut entries: Vec<_> = keys
                .into_iter()
                .map(|(code, source_index)| Entry {
                    text: "词",
                    code,
                    weight: 0.0,
                    source_index,
                })
                .collect();
            sort_entries(&mut entries);
            assert!(
                entries
                    .iter()
                    .map(|entry| (entry.code, entry.source_index))
                    .eq(expected.iter().copied())
            );
        }
    }
}
