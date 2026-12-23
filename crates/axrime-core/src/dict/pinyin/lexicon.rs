use crate::spelling::{DirectGraph, Edge, SyllableId, SyllableIndex};
use crate::{Candidate, MatchKind};

use super::{PhraseMatch, PinyinDictionary};

pub(crate) struct PersonalSyllables {
    combined: Option<SyllableIndex>,
    personal_ids: Vec<Option<SyllableId>>,
}

impl PersonalSyllables {
    pub(crate) fn new(system: &PinyinDictionary, personal: &PinyinDictionary) -> Self {
        let spellings = personal.syllables.syllables_in_id_order();
        let original = &system.syllables;
        let combined = spellings
            .iter()
            .any(|spelling| original.id(spelling).is_none())
            .then(|| {
                let mut index = SyllableIndex::default();
                // Keep the system IDs so the compiled index can use this graph directly.
                for spelling in original
                    .syllables_in_id_order()
                    .into_iter()
                    .chain(spellings.iter().copied())
                {
                    index.intern(spelling);
                }
                if let Some(algebra) = original.algebra() {
                    index.apply_algebra(algebra.clone());
                }
                index
            });
        let spelling_index = combined.as_ref().unwrap_or(original);
        let mut personal_ids = vec![None; spelling_index.len()];
        for (personal_id, spelling) in spellings.into_iter().enumerate() {
            let id = spelling_index
                .id(spelling)
                .expect("personal syllable in shared index");
            personal_ids[id] = Some(personal_id);
        }
        Self {
            combined,
            personal_ids,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PinyinLexicon<'a> {
    pub system: &'a PinyinDictionary,
    pub personal: Option<(&'a PinyinDictionary, &'a PersonalSyllables)>,
}

impl<'a> PinyinLexicon<'a> {
    pub(crate) fn syllables(self) -> &'a SyllableIndex {
        self.personal
            .and_then(|(_, spelling)| spelling.combined.as_ref())
            .unwrap_or(&self.system.syllables)
    }

    pub(crate) fn lookup(self, graph: &[Vec<Edge>], start: usize) -> Vec<PhraseMatch<'a>> {
        let mut matches = self.system.lookup(graph, start, None);
        if let Some((dictionary, spelling)) = self.personal {
            matches.extend(dictionary.lookup(graph, start, Some(&spelling.personal_ids)));
        }
        matches
    }

    pub(crate) fn lookup_direct(
        self,
        graph: &DirectGraph<'_>,
        start: usize,
    ) -> Vec<PhraseMatch<'a>> {
        let mut matches = self.system.lookup_direct(graph, start, None);
        if let Some((dictionary, spelling)) = self.personal {
            matches.extend(dictionary.lookup_direct(graph, start, Some(&spelling.personal_ids)));
        }
        matches
    }

    pub(crate) fn contains_personal(self, candidate: &Candidate) -> bool {
        self.personal.is_some_and(|(dictionary, _)| {
            dictionary.contains_phrase(&candidate.text, &candidate.code)
        })
    }

    pub(crate) fn personal_exact_count(self, candidates: &[Candidate]) -> usize {
        candidates
            .iter()
            .take_while(|candidate| {
                candidate.match_kind == MatchKind::Exact && self.contains_personal(candidate)
            })
            .count()
    }
}
