use std::collections::HashMap;

use crate::spelling::{Edge, SyllableId, SyllableIndex};

use super::{DictionaryError, Entry, SortOrder, source};

#[derive(Debug, Default)]
struct PhraseNode {
    next: HashMap<SyllableId, usize>,
    entries: Vec<usize>,
}

/// Full-pinyin dictionary indexed by sequences of syllables.
#[derive(Debug)]
pub struct PinyinDictionary {
    source: source::DictionarySource,
    sentence_weight_normalizer: f64,
    syllables: SyllableIndex,
    phrases: Vec<PhraseNode>,
}

impl PinyinDictionary {
    /// Codes contain lowercase syllables separated by single ASCII spaces.
    pub fn parse(source: &str) -> Result<Self, DictionaryError> {
        let source = source::parse(source, |code| {
            if code.split(' ').all(|syllable| {
                !syllable.is_empty() && syllable.bytes().all(|byte| byte.is_ascii_lowercase())
            }) {
                Ok(())
            } else {
                Err("pinyin code must contain lowercase syllables separated by single spaces")
            }
        })?;
        let mut syllables = SyllableIndex::default();
        let mut phrases = vec![PhraseNode::default()];
        for (entry_index, entry) in source.entries.iter().enumerate() {
            let mut node = 0;
            for syllable in entry.code.split(' ') {
                let syllable = syllables.intern(syllable);
                let next = phrases.len();
                let child = *phrases[node].next.entry(syllable).or_insert(next);
                if child == next {
                    phrases.push(PhraseNode::default());
                }
                node = child;
            }
            phrases[node].entries.push(entry_index);
        }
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
        Ok(Self {
            source,
            sentence_weight_normalizer,
            syllables,
            phrases,
        })
    }

    pub fn name(&self) -> &str {
        &self.source.name
    }

    pub fn version(&self) -> &str {
        &self.source.version
    }

    pub(crate) fn sort_order(&self) -> SortOrder {
        self.source.sort_order
    }

    pub(crate) fn sentence_weight_normalizer(&self) -> f64 {
        self.sentence_weight_normalizer
    }

    pub(crate) fn graph(&self, input: &str) -> Vec<Vec<Edge>> {
        self.syllables.graph(input)
    }

    pub(crate) fn correction_graph(
        &self,
        input: &str,
        exact: &[Vec<Edge>],
    ) -> Option<Vec<Vec<Edge>>> {
        self.syllables.correction_graph(input, exact)
    }

    pub(crate) fn lookup(&self, edges: &[Vec<Edge>], start: usize) -> Vec<(usize, &Entry)> {
        let mut stack = vec![(start, 0)];
        let mut matches = Vec::new();
        while let Some((offset, node)) = stack.pop() {
            let node = &self.phrases[node];
            matches.extend(
                node.entries
                    .iter()
                    .map(|&index| (offset, &self.source.entries[index])),
            );
            for edge in &edges[offset] {
                if let Some(&child) = node.next.get(&edge.syllable) {
                    stack.push((edge.end, child));
                }
            }
        }
        matches
    }
}
