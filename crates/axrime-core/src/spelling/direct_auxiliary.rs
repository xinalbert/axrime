use super::{Edge, skip_separator};
use crate::AuxiliaryCodes;

/// A spelling edge may additionally constrain the character it produces.
#[derive(Clone, Copy)]
pub(crate) struct DirectEdge<'a> {
    pub(crate) spelling: Edge,
    pub(crate) prefix: Option<&'a str>,
}

pub(crate) struct DirectGraph<'a> {
    pub(crate) edges: Vec<Vec<DirectEdge<'a>>>,
    pub(crate) codes: &'a AuxiliaryCodes,
}

pub(super) fn graph<'a>(
    input: &'a str,
    codes: &'a AuxiliaryCodes,
    index: &super::DoublePinyinIndex,
) -> Option<DirectGraph<'a>> {
    let raw = input.as_bytes();
    let mut edges = vec![Vec::new(); raw.len() + 1];
    let mut reachable = vec![false; edges.len()];
    reachable[0] = true;
    let mut constrained = false;
    let mut locks = input
        .match_indices('/')
        .map(|(end, _)| end.checked_sub(4))
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .peekable();
    let mut locked_through = 0;
    for start in 0..raw.len() {
        if !reachable[start] || start < locked_through {
            continue;
        }
        let locked = locks.peek() == Some(&start);
        let limit = locks.peek().copied().unwrap_or(raw.len());
        for (syllable_bytes, ids) in index.exact_prefixes(&raw[start..]) {
            let end = start + syllable_bytes;
            if locked && syllable_bytes == 2 {
                let prefix = &input[end..end + 2];
                let next = skip_separator(input, end + 3);
                extend(&mut edges[start], ids, next, Some(prefix));
                reachable[next] = true;
                constrained = true;
            } else if !locked && end <= limit {
                let normal_end = skip_separator(input, end);
                extend(&mut edges[start], ids, normal_end, None);
                reachable[normal_end] = true;
                if syllable_bytes == 2 && end < limit && raw[end].is_ascii_lowercase() {
                    let next = skip_separator(input, end + 1);
                    extend(&mut edges[start], ids, next, Some(&input[end..end + 1]));
                    reachable[next] = true;
                    constrained = true;
                }
            }
        }
        if locked {
            locks.next();
            locked_through = start + 5;
        }
    }
    constrained.then_some(DirectGraph { edges, codes })
}

fn extend<'a>(
    edges: &mut Vec<DirectEdge<'a>>,
    ids: &[super::SyllableId],
    end: usize,
    prefix: Option<&'a str>,
) {
    edges.extend(ids.iter().map(|&id| DirectEdge {
        spelling: Edge::new(end, id),
        prefix,
    }));
}
