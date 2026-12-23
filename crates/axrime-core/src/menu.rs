use crate::{Candidate, MatchKind};

#[derive(Debug, Clone, Copy)]
pub struct CandidatePage<'a> {
    /// Zero-based page number.
    pub number: usize,
    /// Whether numbers label and select the candidates.
    pub number_keys: bool,
    pub is_last: bool,
    /// Zero-based index within this page.
    pub selected_index: usize,
    pub candidates: &'a [Candidate],
}

impl CandidatePage<'_> {
    pub fn uses_number_keys(self) -> bool {
        self.number_keys
            && self
                .candidates
                .first()
                .is_some_and(|candidate| candidate.match_kind != MatchKind::Utility)
    }

    pub fn is_paginated(self) -> bool {
        self.number > 0 || !self.is_last
    }
}

pub(crate) struct Menu {
    candidates: Vec<Candidate>,
    page_size: usize,
    selected: usize,
}

impl Menu {
    pub(crate) fn new(page_size: usize) -> Self {
        Self {
            candidates: Vec::new(),
            page_size,
            selected: 0,
        }
    }

    pub(crate) fn replace(&mut self, candidates: Vec<Candidate>) {
        self.candidates = candidates;
        self.selected = 0;
    }

    pub(crate) fn page_size(&self) -> usize {
        self.page_size
    }

    pub(crate) fn set_page_size(&mut self, page_size: usize) {
        debug_assert!(self.candidates.is_empty());
        self.page_size = page_size;
    }

    pub(crate) fn page(&self) -> Option<CandidatePage<'_>> {
        if self.candidates.is_empty() {
            return None;
        }
        let number = self.selected / self.page_size;
        let start = number * self.page_size;
        let end = (start + self.page_size).min(self.candidates.len());
        Some(CandidatePage {
            number,
            number_keys: true,
            is_last: end == self.candidates.len(),
            selected_index: self.selected - start,
            candidates: &self.candidates[start..end],
        })
    }

    pub(crate) fn selected(&self) -> Option<&Candidate> {
        self.candidates.get(self.selected)
    }

    pub(crate) fn move_selection(&mut self, forward: bool) {
        self.selected = if forward {
            (self.selected + 1).min(self.candidates.len().saturating_sub(1))
        } else {
            self.selected.saturating_sub(1)
        };
    }

    pub(crate) fn select_nearest(&mut self, index: usize) {
        self.selected = index.min(self.candidates.len().saturating_sub(1));
    }

    pub(crate) fn move_page(&mut self, forward: bool) {
        let Some(page) = self.page() else {
            return;
        };
        if forward && !page.is_last {
            self.selected = (page.number + 1) * self.page_size;
        } else if !forward && page.number > 0 {
            self.selected = (page.number - 1) * self.page_size;
        }
    }
}
