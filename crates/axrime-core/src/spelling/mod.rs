use std::collections::HashMap;

pub(crate) type SyllableId = usize;

const MAX_CORRECTED_SYLLABLE_LEN: usize = 6;
const MAX_FUZZY_PREFIX_LEN: usize = 5;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Edge {
    pub end: usize,
    pub syllable: SyllableId,
}

#[derive(Debug, Default)]
pub(crate) struct SyllableIndex {
    ids: HashMap<String, SyllableId>,
    prefixes: HashMap<Box<str>, Vec<SyllableId>>,
    max_len: usize,
}

impl SyllableIndex {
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
    pub(crate) fn graph(&self, input: &str) -> Vec<Vec<Edge>> {
        self.build_graph(input, false)
    }

    pub(crate) fn fuzzy_graph(&self, input: &str) -> Vec<Vec<Edge>> {
        self.build_graph(input, true)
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
                            .extend(syllables.iter().map(|&syllable| Edge { end, syllable }));
                    }
                }
            }
        }

        edges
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
                        syllable: edge.syllable,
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
                    syllable: edge.syllable,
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
                    outgoing.push(Edge {
                        end: 2 * end + 1,
                        syllable,
                    });
                }
            }
        }
        has_correction.then_some(graph)
    }

    fn exact_edges<'a>(&'a self, input: &'a str, start: usize) -> impl Iterator<Item = Edge> + 'a {
        letter_ends(input, start, self.max_len).filter_map(move |syllable_end| {
            let &syllable = self.ids.get(&input[start..syllable_end])?;
            let end = skip_separator(input, syllable_end);
            Some(Edge { end, syllable })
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

        let edges = index.graph("changan");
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
