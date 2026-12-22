use std::sync::Arc;

use crate::engine::{EngineDictionary, validate_page_size};
use crate::menu::Menu;
use crate::translator::{mixed, script, table};
use crate::{
    Candidate, CandidatePage, KeyEvent, KeyOutcome, LearnedFrequencies, MatchKind, PinyinDictionary,
};

#[derive(Debug, Clone, Copy)]
pub struct SessionView<'a> {
    pub preedit: &'a str,
    /// Byte offset in the displayed preedit string.
    pub caret_byte: usize,
    pub page: Option<CandidatePage<'a>>,
}

pub struct Session {
    dictionary: Arc<EngineDictionary>,
    personal: Option<Arc<PinyinDictionary>>,
    mixed_input: bool,
    input: String,
    previous_word: Option<Box<str>>,
    learning: Option<Arc<LearnedFrequencies>>,
    sensitive: bool,
    selected_candidates: Vec<Candidate>,
    confirmed: Vec<Candidate>,
    preedit: String,
    menu: Menu,
}

impl Session {
    pub(crate) fn new(
        dictionary: Arc<EngineDictionary>,
        personal: Option<Arc<PinyinDictionary>>,
        mixed_input: bool,
        page_size: usize,
    ) -> Self {
        Self {
            dictionary,
            personal,
            mixed_input,
            input: String::new(),
            previous_word: None,
            learning: None,
            sensitive: false,
            selected_candidates: Vec::new(),
            confirmed: Vec::new(),
            preedit: String::new(),
            menu: Menu::new(page_size),
        }
    }

    pub fn view(&self) -> SessionView<'_> {
        let preedit = if self.confirmed.is_empty() {
            &self.input
        } else {
            &self.preedit
        };
        SessionView {
            preedit,
            caret_byte: preedit.len(),
            page: self.menu.page(),
        }
    }

    /// Supply the immediately preceding word for the next candidate lookup.
    /// Pass `None` to clear it. Candidates already visible retain their order.
    pub fn set_previous_word(&mut self, word: Option<&str>) {
        self.previous_word = word.filter(|_| !self.sensitive).map(Into::into);
    }

    /// Set the ranking data for the next lookup. The visible menu retains its order.
    pub fn set_learning(&mut self, frequencies: Option<Arc<LearnedFrequencies>>) {
        self.learning = frequencies;
        self.selected_candidates.clear();
    }

    /// Discard composition and contextual state when moving into or out of sensitive input.
    pub fn set_sensitive(&mut self, sensitive: bool) {
        if sensitive != self.sensitive {
            self.clear();
            self.previous_word = None;
            self.selected_candidates.clear();
            self.sensitive = sensitive;
        }
    }

    /// Consume feedback for the most recent complete dictionary selection.
    pub fn take_selected_candidates(&mut self) -> Vec<Candidate> {
        std::mem::take(&mut self.selected_candidates)
    }

    pub fn page_size(&self) -> usize {
        self.menu.page_size()
    }

    /// Query the adapter's settings on the first letter of a new composition.
    /// If a valid size is unavailable, retain the current size.
    pub fn process_key_with_page_size(
        &mut self,
        key: KeyEvent,
        page_size: impl FnOnce() -> Option<usize>,
    ) -> KeyOutcome {
        if self.input.is_empty()
            && matches!(key, KeyEvent::Char('a'..='z'))
            && let Some(size) = page_size().filter(|size| validate_page_size(*size).is_ok())
        {
            self.menu.set_page_size(size);
        }
        self.process_key(key)
    }

    pub fn process_key(&mut self, key: KeyEvent) -> KeyOutcome {
        self.selected_candidates.clear();
        match key {
            KeyEvent::Char(ch)
                if ch.is_ascii_lowercase() || (ch == '\'' && self.accepts_separator()) =>
            {
                self.input.push(ch);
                self.refresh();
            }
            KeyEvent::Backspace if !self.input.is_empty() => {
                if self.input.len() == self.confirmed_end() {
                    self.confirmed.pop();
                } else {
                    self.input.pop();
                }
                self.refresh();
            }
            KeyEvent::Escape if !self.input.is_empty() => self.clear(),
            KeyEvent::Enter => return self.commit_preedit(),
            KeyEvent::Space | KeyEvent::Char(' ') if !self.input.is_empty() => {
                return match self.menu.selected().cloned() {
                    Some(candidate) => self.confirm(candidate),
                    None => self.commit_preedit(),
                };
            }
            KeyEvent::Char(digit @ '1'..='9') => return self.select(digit as usize - '1' as usize),
            KeyEvent::Up | KeyEvent::Down if self.menu.selected().is_some() => {
                self.menu.move_selection(key == KeyEvent::Down);
            }
            KeyEvent::PageUp | KeyEvent::PageDown if self.menu.selected().is_some() => {
                self.menu.move_page(key == KeyEvent::PageDown);
            }
            KeyEvent::Char(ch @ ('-' | '='))
                if self.menu.page().is_some_and(|page| page.is_paginated()) =>
            {
                self.menu.move_page(ch == '=');
            }
            _ => return KeyOutcome::Unhandled,
        }
        KeyOutcome::Handled
    }

    fn select(&mut self, index: usize) -> KeyOutcome {
        let Some(page) = self.menu.page() else {
            return KeyOutcome::Unhandled;
        };
        let Some(candidate) = page.candidates.get(index) else {
            return KeyOutcome::Handled;
        };
        self.confirm(candidate.clone())
    }

    fn confirm(&mut self, candidate: Candidate) -> KeyOutcome {
        debug_assert_eq!(candidate.input_range.start, self.confirmed_end());
        debug_assert!(!candidate.input_range.is_empty());
        debug_assert!(candidate.input_range.end <= self.input.len());
        self.confirmed.push(candidate);
        if self.confirmed_end() == self.input.len() {
            if !self.sensitive
                && self.learning.is_some()
                && matches!(self.dictionary.as_ref(), EngineDictionary::Pinyin { .. })
            {
                self.selected_candidates.extend(
                    self.confirmed
                        .iter()
                        .filter(|candidate| {
                            matches!(candidate.match_kind, MatchKind::Exact | MatchKind::Partial)
                        })
                        .cloned(),
                );
            }
            return self.finish_preedit();
        }
        self.refresh();
        KeyOutcome::Handled
    }

    /// Commit confirmed segments followed by the remaining input, without selecting a candidate.
    pub fn commit_preedit(&mut self) -> KeyOutcome {
        self.selected_candidates.clear();
        self.finish_preedit()
    }

    fn finish_preedit(&mut self) -> KeyOutcome {
        if self.input.is_empty() {
            return KeyOutcome::Unhandled;
        }
        let mut text = String::new();
        for candidate in &self.confirmed {
            text.push_str(&candidate.text);
        }
        text.push_str(&self.input[self.confirmed_end()..]);
        self.clear();
        KeyOutcome::Commit(text)
    }

    fn clear(&mut self) {
        self.input.clear();
        self.confirmed.clear();
        self.preedit.clear();
        self.menu.replace(Vec::new());
    }

    fn confirmed_end(&self) -> usize {
        self.confirmed.last().map_or(0, |part| part.input_range.end)
    }

    fn accepts_separator(&self) -> bool {
        matches!(self.dictionary.as_ref(), EngineDictionary::Pinyin { .. })
            && self.input.len() > self.confirmed_end()
            && !self.input.ends_with('\'')
    }

    fn refresh(&mut self) {
        let start = self.confirmed_end();
        let suffix = &self.input[start..];
        let mut candidates = match self.dictionary.as_ref() {
            EngineDictionary::Table(dictionary) => table::translate(dictionary, suffix),
            EngineDictionary::Pinyin { dictionary, bigram } => {
                let previous_word = self
                    .confirmed
                    .last()
                    .map(|part| part.text.as_ref())
                    .or(self.previous_word.as_deref())
                    .filter(|_| !self.sensitive);
                let mut candidates =
                    script::translate(dictionary, suffix, bigram.as_ref(), previous_word);
                if self.mixed_input
                    && let Some(candidate) =
                        mixed::translate(dictionary, suffix, bigram.as_ref(), previous_word)
                {
                    let exact = candidates
                        .partition_point(|candidate| candidate.match_kind == MatchKind::Exact);
                    if !candidates.iter().any(|existing| {
                        existing.input_range == candidate.input_range
                            && existing.text == candidate.text
                    }) {
                        candidates.insert(exact, candidate);
                    }
                }
                candidates
            }
        };
        let personal_count = self.personal.as_ref().map_or(0, |dictionary| {
            script::prepend_personal_matches(dictionary, suffix, &mut candidates)
        });
        if !self.sensitive
            && let Some(learning) = &self.learning
        {
            let exact_count =
                candidates.partition_point(|candidate| candidate.match_kind == MatchKind::Exact);
            learning.rank_exact(&mut candidates[..personal_count]);
            learning.rank_exact(&mut candidates[personal_count..exact_count]);
        }
        self.preedit.clear();
        if !self.confirmed.is_empty() {
            for part in &self.confirmed {
                self.preedit.push_str(&part.text);
            }
            self.preedit.push_str(suffix);
            for candidate in &mut candidates {
                candidate.input_range.start += start;
                candidate.input_range.end += start;
            }
        }
        self.menu.replace(candidates);
    }
}
