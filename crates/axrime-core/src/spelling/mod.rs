use std::collections::HashMap;
use std::sync::OnceLock;

mod algebra;
mod direct_auxiliary;
mod double_pinyin;
mod flypy;
pub(crate) mod zhuyin;

use algebra::AlgebraIndex;
pub use algebra::{SpellingAlgebra, SpellingAlgebraError};
pub(crate) use direct_auxiliary::DirectGraph;
use flypy::DoublePinyinIndex;

/// Layout used to spell words from a full-pinyin dictionary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PinyinLayout {
    #[default]
    Full,
    Flypy,
    Ziranma,
    Microsoft,
    Sogou,
    Abc,
    Xiaolang,
    Shoudao,
    Jiajia,
    Ziguang,
    Zhuyin,
}

impl PinyinLayout {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Flypy => "flypy",
            Self::Ziranma => "ziranma",
            Self::Microsoft => "microsoft",
            Self::Sogou => "sogou",
            Self::Abc => "abc",
            Self::Xiaolang => "xiaolang",
            Self::Shoudao => "shoudao",
            Self::Jiajia => "jiajia",
            Self::Ziguang => "ziguang",
            Self::Zhuyin => "zhuyin",
        }
    }

    pub const fn is_double_pinyin(self) -> bool {
        !matches!(self, Self::Full | Self::Zhuyin)
    }

    pub const fn uses_semicolon(self) -> bool {
        matches!(self, Self::Microsoft | Self::Sogou | Self::Ziguang)
    }
}

impl std::str::FromStr for PinyinLayout {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "full" => Ok(Self::Full),
            "flypy" => Ok(Self::Flypy),
            "ziranma" => Ok(Self::Ziranma),
            "microsoft" => Ok(Self::Microsoft),
            "sogou" => Ok(Self::Sogou),
            "abc" => Ok(Self::Abc),
            "xiaolang" => Ok(Self::Xiaolang),
            "shoudao" => Ok(Self::Shoudao),
            "jiajia" => Ok(Self::Jiajia),
            "ziguang" => Ok(Self::Ziguang),
            "zhuyin" => Ok(Self::Zhuyin),
            _ => Err("unknown pinyin layout"),
        }
    }
}

pub(crate) type SyllableId = usize;

const MAX_CORRECTED_SYLLABLE_LEN: usize = 6;
const MAX_FUZZY_PREFIX_LEN: usize = 5;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Edge {
    pub end: usize,
    pub syllable: SyllableId,
    pub quality: SpellingQuality,
}

impl Edge {
    fn new(end: usize, syllable: SyllableId) -> Self {
        Self {
            end,
            syllable,
            quality: SpellingQuality::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum SpellingKind {
    #[default]
    Normal,
    Fuzzy,
    Abbreviation,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct SpellingQuality {
    pub kind: SpellingKind,
    pub penalties: u16,
    pub corrections: u16,
}

impl SpellingQuality {
    pub fn combine(self, other: Self) -> Self {
        Self {
            kind: self.kind.max(other.kind),
            penalties: self.penalties.saturating_add(other.penalties),
            corrections: self.corrections.saturating_add(other.corrections),
        }
    }

    fn merge(&mut self, other: Self) {
        let other_is_clean = other.corrections == 0;
        let self_is_clean = self.corrections == 0;
        if self_is_clean != other_is_clean {
            if other_is_clean {
                *self = other;
            }
            return;
        }
        self.kind = self.kind.min(other.kind);
        if other.log_penalty() < self.log_penalty() {
            self.corrections = other.corrections;
            self.penalties = other.penalties;
        }
    }

    pub fn adjusted_weight(self, weight: f64) -> f64 {
        if (self.penalties == 0 && self.corrections == 0) || weight == 0.0 {
            return weight;
        }
        let factor = 0.5_f64.powi(i32::from(self.penalties).min(1075))
            * 0.01_f64.powi(i32::from(self.corrections));
        if weight.is_sign_positive() {
            weight * factor
        } else {
            weight / factor
        }
    }

    pub fn log_penalty(self) -> f64 {
        f64::from(self.penalties) * std::f64::consts::LN_2
            + 2.0 * std::f64::consts::LN_10 * f64::from(self.corrections)
    }
}

#[derive(Debug, Default)]
pub(crate) struct SyllableIndex {
    ids: HashMap<String, SyllableId>,
    prefixes: HashMap<Box<str>, Vec<SyllableId>>,
    max_len: usize,
    flypy: OnceLock<Box<DoublePinyinIndex>>,
    other_double_pinyin: OnceLock<Box<[OnceLock<DoublePinyinIndex>; 8]>>,
    zhuyin: OnceLock<Box<zhuyin::ZhuyinIndex>>,
    projected: Option<Box<Projection>>,
}

#[derive(Debug)]
struct Projection {
    algebra: SpellingAlgebra,
    index: AlgebraIndex,
}

impl SyllableIndex {
    pub(crate) fn id(&self, spelling: &str) -> Option<SyllableId> {
        self.ids.get(spelling).copied()
    }

    pub(crate) fn len(&self) -> usize {
        self.ids.len()
    }

    pub(crate) fn syllables_in_id_order(&self) -> Vec<&str> {
        let mut syllables = vec![""; self.ids.len()];
        for (syllable, &id) in &self.ids {
            syllables[id] = syllable;
        }
        syllables
    }

    pub(crate) fn apply_algebra(&mut self, algebra: SpellingAlgebra) {
        let index = AlgebraIndex::new(&self.ids, &algebra);
        self.projected = Some(Box::new(Projection { algebra, index }));
    }

    pub(crate) fn algebra(&self) -> Option<&SpellingAlgebra> {
        self.projected
            .as_ref()
            .map(|projection| &projection.algebra)
    }

    pub(crate) fn intern(&mut self, syllable: &str) -> SyllableId {
        if let Some(&id) = self.ids.get(syllable) {
            return id;
        }
        let id = self.ids.len();
        self.ids.insert(syllable.to_owned(), id);
        for end in (1..syllable.len()).take(MAX_FUZZY_PREFIX_LEN) {
            self.prefixes
                .entry(syllable[..end].into())
                .or_default()
                .push(id);
        }
        self.max_len = self.max_len.max(syllable.len());
        id
    }

    /// Keep every syllable edge reachable from the beginning of the input.
    pub(crate) fn graph(&self, input: &str, layout: PinyinLayout, fuzzy: bool) -> Vec<Vec<Edge>> {
        match layout {
            PinyinLayout::Full => match &self.projected {
                Some(projection) => projection.index.graph(input, fuzzy),
                None => self.build_graph(input, fuzzy),
            },
            PinyinLayout::Zhuyin => self
                .zhuyin
                .get_or_init(|| Box::new(zhuyin::ZhuyinIndex::new(&self.ids)))
                .graph(input, fuzzy),
            layout => self.double_pinyin(layout).graph(input, fuzzy),
        }
    }

    fn double_pinyin(&self, layout: PinyinLayout) -> &DoublePinyinIndex {
        debug_assert!(layout.is_double_pinyin());
        if layout == PinyinLayout::Flypy {
            self.flypy
                .get_or_init(|| Box::new(DoublePinyinIndex::new(&self.ids, layout)))
        } else {
            let slot = layout as usize - PinyinLayout::Ziranma as usize;
            self.other_double_pinyin.get_or_init(Box::default)[slot]
                .get_or_init(|| DoublePinyinIndex::new(&self.ids, layout))
        }
    }

    pub(crate) fn direct_graph<'a>(
        &self,
        input: &'a str,
        layout: PinyinLayout,
        codes: &'a crate::AuxiliaryCodes,
    ) -> Option<DirectGraph<'a>> {
        direct_auxiliary::graph(input, codes, self.double_pinyin(layout))
    }

    fn build_graph(&self, input: &str, fuzzy: bool) -> Vec<Vec<Edge>> {
        let mut edges = vec![Vec::new(); input.len() + 1];
        let mut reachable = vec![false; edges.len()];
        reachable[0] = true;

        for start in 0..input.len() {
            if !reachable[start] {
                continue;
            }
            for edge in self.exact_edges(input, start) {
                reachable[edge.end] = true;
                edges[start].push(edge);
            }
            if fuzzy {
                for syllable_end in letter_ends(input, start, MAX_FUZZY_PREFIX_LEN) {
                    let prefix = &input[start..syllable_end];
                    let end = skip_separator(input, syllable_end);
                    if prefix.len() != 1
                        && !matches!(prefix, "zh" | "ch" | "sh")
                        && end == syllable_end
                        && end != input.len()
                    {
                        continue;
                    }
                    if let Some(syllables) = self.prefixes.get(prefix) {
                        reachable[end] = true;
                        edges[start]
                            .extend(syllables.iter().map(|&syllable| Edge::new(end, syllable)));
                    }
                }
            }
        }

        edges
    }

    pub(crate) fn tail_completion_graph(
        &self,
        input: &str,
        exact: &[Vec<Edge>],
    ) -> Option<Vec<Vec<Edge>>> {
        let first = 1.max(input.len().saturating_sub(MAX_FUZZY_PREFIX_LEN));
        let mut graph = None;
        for start in first..input.len() {
            // Leave a repeated final letter such as zhongg to typo correction.
            if input.len() - start == 1 && input.as_bytes()[start - 1] == input.as_bytes()[start] {
                continue;
            }
            let Some(syllables) = input.get(start..).and_then(|tail| self.prefixes.get(tail))
            else {
                continue;
            };
            if exact[..start]
                .iter()
                .flatten()
                .any(|edge| edge.end == start)
            {
                graph.get_or_insert_with(|| exact.to_vec())[start]
                    .extend(syllables.iter().map(|&id| Edge::new(input.len(), id)));
            }
        }
        graph
    }

    /// Each byte offset has two positions, before and after spending the edit.
    /// Complete corrected paths start at position 0 and end at the last position.
    pub(crate) fn correction_graph(
        &self,
        input: &str,
        exact: &[Vec<Edge>],
    ) -> Option<Vec<Vec<Edge>>> {
        let mut graph = vec![Vec::new(); exact.len() * 2];
        let mut clean_suffix = vec![false; exact.len()];
        clean_suffix[input.len()] = true;
        for start in (0..input.len()).rev() {
            for edge in self.exact_edges(input, start) {
                if clean_suffix[edge.end] {
                    clean_suffix[start] = true;
                    graph[2 * start + 1].push(Edge {
                        end: 2 * edge.end + 1,
                        ..edge
                    });
                }
            }
        }

        let mut clean_prefix = vec![false; exact.len()];
        clean_prefix[0] = true;
        let mut has_correction = false;
        for start in 0..input.len() {
            if !clean_prefix[start] {
                continue;
            }
            let outgoing = &mut graph[2 * start];
            for edge in &exact[start] {
                clean_prefix[edge.end] = true;
                outgoing.push(Edge {
                    end: 2 * edge.end,
                    ..*edge
                });
            }
            let max_raw_len = self.max_len.min(MAX_CORRECTED_SYLLABLE_LEN) + 1;
            for syllable_end in letter_ends(input, start, max_raw_len).skip(1) {
                let end = skip_separator(input, syllable_end);
                if !clean_suffix[end] {
                    continue;
                }
                for syllable in self.corrections(&input[start..syllable_end]) {
                    has_correction = true;
                    outgoing.push(Edge::new(2 * end + 1, syllable));
                }
            }
        }
        has_correction.then_some(graph)
    }

    fn exact_edges<'a>(&'a self, input: &'a str, start: usize) -> impl Iterator<Item = Edge> + 'a {
        letter_ends(input, start, self.max_len).filter_map(move |syllable_end| {
            let &syllable = self.ids.get(&input[start..syllable_end])?;
            let end = skip_separator(input, syllable_end);
            Some(Edge::new(end, syllable))
        })
    }

    fn corrections(&self, input: &str) -> Vec<SyllableId> {
        let raw = input.as_bytes();
        let max_len = self.max_len.min(MAX_CORRECTED_SYLLABLE_LEN);

        let find = |spelling: &[u8]| {
            let spelling = str::from_utf8(spelling).expect("edited spelling is ASCII");
            self.ids.get(spelling).copied()
        };
        let mut syllables = Vec::new();
        let mut spelling = raw.to_vec();
        if raw.len() <= max_len {
            for (index, pair) in raw.windows(2).enumerate() {
                if pair[0] != pair[1] {
                    spelling.swap(index, index + 1);
                    syllables.extend(find(&spelling));
                    spelling.swap(index, index + 1);
                }
            }
        }
        for (index, &byte) in raw.iter().enumerate() {
            // Deleting any letter in an identical run yields the same spelling.
            if index == 0 || raw[index - 1] != byte {
                spelling.remove(index);
                syllables.extend(find(&spelling));
                spelling.insert(index, byte);
            }
        }
        syllables
    }
}

fn letter_ends(input: &str, start: usize, limit: usize) -> impl Iterator<Item = usize> + '_ {
    input.as_bytes()[start..]
        .iter()
        .take(limit)
        .take_while(|byte| byte.is_ascii_lowercase())
        .enumerate()
        .map(move |(offset, _)| start + offset + 1)
}

fn skip_separator(input: &str, end: usize) -> usize {
    end + usize::from(input.as_bytes().get(end) == Some(&b'\''))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changan_keeps_both_complete_paths_and_the_cha_prefix() {
        let mut index = SyllableIndex::default();
        let cha = index.intern("cha");
        let chan = index.intern("chan");
        let chang = index.intern("chang");
        let gan = index.intern("gan");
        let an = index.intern("an");

        let edges = index.graph("changan", PinyinLayout::Full, false);
        let outgoing = |start: usize| {
            edges[start]
                .iter()
                .map(|edge| (edge.end, edge.syllable))
                .collect::<Vec<_>>()
        };
        assert_eq!(outgoing(0), [(3, cha), (4, chan), (5, chang)]);
        assert!(outgoing(3).is_empty());
        assert_eq!(outgoing(4), [(7, gan)]);
        assert_eq!(outgoing(5), [(7, an)]);
    }
}
