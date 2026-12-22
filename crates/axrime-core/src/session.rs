use std::sync::Arc;

use crate::engine::{EngineDictionary, validate_page_size};
use crate::menu::Menu;
use crate::translator::{script, table};
use crate::{Candidate, CandidatePage, KeyEvent, KeyOutcome};

#[derive(Debug, Clone, Copy)]
pub struct SessionView<'a> {
    pub preedit: &'a str,
    /// Byte offset in the displayed preedit string.
    pub caret_byte: usize,
    pub page: Option<CandidatePage<'a>>,
}

pub struct Session {
    dictionary: Arc<EngineDictionary>,
    input: String,
    previous_word: Option<Box<str>>,
    confirmed: Vec<Candidate>,
    preedit: String,
    menu: Menu,
}

impl Session {
    pub(crate) fn new(dictionary: Arc<EngineDictionary>, page_size: usize) -> Self {
        Self {
            dictionary,
            input: String::new(),
            previous_word: None,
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
        self.previous_word = word.map(Into::into);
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
            return self.commit_preedit();
        }
        self.refresh();
        KeyOutcome::Handled
    }

    /// Commit confirmed segments followed by the remaining input, without selecting a candidate.
    pub fn commit_preedit(&mut self) -> KeyOutcome {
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
                    .or(self.previous_word.as_deref());
                script::translate(dictionary, suffix, bigram.as_ref(), previous_word)
            }
        };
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
