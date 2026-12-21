use std::collections::HashMap;

pub(crate) type SyllableId = usize;

const MAX_CORRECTED_SYLLABLE_LEN: usize = 6;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Edge {
    pub end: usize,
    pub syllable: SyllableId,
}

#[derive(Debug, Default)]
pub(crate) struct SyllableIndex {
    ids: HashMap<String, SyllableId>,
    max_len: usize,
}

impl SyllableIndex {
    pub(crate) fn intern(&mut self, syllable: &str) -> SyllableId {
        if let Some(&id) = self.ids.get(syllable) {
            return id;
        }
        let id = self.ids.len();
        self.ids.insert(syllable.to_owned(), id);
        self.max_len = self.max_len.max(syllable.len());
        id
    }

    /// Keep every syllable edge reachable from the beginning of the input.
    pub(crate) fn graph(&self, input: &str) -> Vec<Vec<Edge>> {
        let bytes = input.as_bytes();
        let mut edges = vec![Vec::new(); bytes.len() + 1];
        let mut reachable = vec![false; edges.len()];
        reachable[0] = true;

        for start in 0..bytes.len() {
            if !reachable[start] {
                continue;
            }
            for (offset, byte) in bytes[start..].iter().take(self.max_len).enumerate() {
                if !byte.is_ascii_lowercase() {
                    break;
                }
                let syllable_end = start + offset + 1;
                if let Some(&syllable) = self.ids.get(&input[start..syllable_end]) {
                    let end = syllable_end + usize::from(bytes.get(syllable_end) == Some(&b'\''));
                    edges[start].push(Edge { end, syllable });
                    reachable[end] = true;
                }
            }
        }

        edges
    }

    pub(crate) fn corrections(&self, input: &str) -> Vec<SyllableId> {
        let raw = input.as_bytes();
        let max_len = self.max_len.min(MAX_CORRECTED_SYLLABLE_LEN);
        if raw.len() < 2 || raw.len() > max_len + 1 || !raw.iter().all(u8::is_ascii_lowercase) {
            return Vec::new();
        }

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
