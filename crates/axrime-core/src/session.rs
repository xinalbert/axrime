use std::sync::Arc;

use crate::engine::{EngineDictionary, validate_page_size};
use crate::menu::Menu;
use crate::punctuation::{Punctuation, Quotes};
use crate::translator::{emoji, mixed, script, shortcut, table, utility::Mode};
use crate::{
    Candidate, CandidatePage, Engine, KeyEvent, KeyOutcome, LearnedFrequencies, MatchKind,
    PinyinDictionary, PinyinLayout,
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
    pinyin_layout: PinyinLayout,
    input: String,
    previous_word: Option<Box<str>>,
    learning: Option<Arc<LearnedFrequencies>>,
    sensitive: bool,
    selected_candidates: Vec<Candidate>,
    personal_phrase: Option<(String, String)>,
    confirmed: Vec<Candidate>,
    preedit: String,
    menu: Menu,
    quotes: Quotes,
}

impl Session {
    pub(crate) fn new(
        dictionary: Arc<EngineDictionary>,
        personal: Option<Arc<PinyinDictionary>>,
        mixed_input: bool,
        pinyin_layout: PinyinLayout,
        page_size: usize,
    ) -> Self {
        Self {
            dictionary,
            personal,
            mixed_input,
            pinyin_layout,
            input: String::new(),
            previous_word: None,
            learning: None,
            sensitive: false,
            selected_candidates: Vec::new(),
            personal_phrase: None,
            confirmed: Vec::new(),
            preedit: String::new(),
            menu: Menu::new(page_size),
            quotes: Quotes::default(),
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
        self.clear_selection_feedback();
    }

    /// Replace the personal dictionary for subsequent lookups without changing the visible menu.
    pub fn set_personal_dictionary(&mut self, dictionary: Option<Arc<PinyinDictionary>>) {
        self.personal = dictionary;
    }

    /// Switch the system dictionary between compositions, preserving session settings and state.
    pub fn set_dictionary_from(&mut self, engine: &Engine) {
        if self.input.is_empty() {
            self.dictionary = Arc::clone(&engine.dictionary);
        }
    }

    /// Change how new pinyin compositions interpret keystrokes.
    pub fn set_pinyin_layout(&mut self, layout: PinyinLayout) {
        if self.input.is_empty() {
            self.pinyin_layout = layout;
        }
    }

    /// The selected dictionary candidate to check for user records. Generated candidates
    /// and candidates in sensitive input fields are ineligible.
    pub fn selected_dictionary_candidate(&self) -> Option<&Candidate> {
        self.menu.selected().filter(|candidate| {
            !self.sensitive
                && matches!(self.dictionary.as_ref(), EngineDictionary::Pinyin { .. })
                && matches!(candidate.match_kind, MatchKind::Exact | MatchKind::Partial)
        })
    }

    /// Apply an explicit candidate-list edit without changing the composition.
    pub fn refresh_user_candidates(
        &mut self,
        personal: Option<Arc<PinyinDictionary>>,
        learning: Option<Arc<LearnedFrequencies>>,
    ) {
        self.set_personal_dictionary(personal);
        self.set_learning(learning);
        if let Some(page) = self.menu.page() {
            let index = page.number * self.menu.page_size() + page.selected_index;
            self.refresh();
            self.menu.select_nearest(index);
        }
    }

    /// Discard composition and contextual state when moving into or out of sensitive input.
    pub fn set_sensitive(&mut self, sensitive: bool) {
        if sensitive != self.sensitive {
            self.reset();
            self.previous_word = None;
            self.sensitive = sensitive;
        }
    }

    pub fn is_sensitive(&self) -> bool {
        self.sensitive
    }

    /// Discard composition and punctuation state when the input client is reset.
    pub fn reset(&mut self) {
        self.clear();
        self.quotes = Quotes::default();
        self.clear_selection_feedback();
    }

    fn clear_selection_feedback(&mut self) {
        self.selected_candidates.clear();
        self.personal_phrase = None;
    }

    /// Whether the character extends a utility composition instead of selecting a candidate.
    pub fn accepts_utility_input(&self, key: char) -> bool {
        self.can_use_utility()
            && self.utility_mode().map_or_else(
                || Mode::starts_with(&self.input, key),
                |mode| mode.accepts(key),
            )
    }

    /// Whether a printable key would be handled, without modifying the session.
    pub fn accepts_char(&self, ch: char) -> bool {
        if self.accepts_utility_input(ch) {
            return true;
        }
        self.utility_mode().is_none()
            && (self.extends_spelling(ch)
                || match ch {
                    '1'..='9' => self.menu.page().is_some(),
                    '-' | '=' => self.menu.page().is_some_and(|page| page.is_paginated()),
                    ' ' => !self.input.is_empty(),
                    _ => self.punctuation(ch).is_some(),
                })
    }

    /// Whether this character would be consumed as punctuation in the current session.
    pub fn accepts_punctuation(&self, key: char) -> bool {
        self.utility_mode().is_none()
            && !self.accepts_utility_input(key)
            && self.punctuation(key).is_some()
    }

    /// Consume feedback for the most recent complete dictionary selection.
    pub fn take_selected_candidates(&mut self) -> Vec<Candidate> {
        std::mem::take(&mut self.selected_candidates)
    }

    /// Consume the new phrase and its full pinyin for a completed segmented selection.
    /// Adapters should persist it after inserting the committed text.
    pub fn take_personal_phrase(&mut self) -> Option<(String, String)> {
        self.personal_phrase.take()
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
        self.clear_selection_feedback();
        let utility_mode = self.utility_mode();
        match key {
            KeyEvent::Char(ch)
                if (utility_mode.is_none() && self.extends_spelling(ch))
                    || self.accepts_utility_input(ch) =>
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
            KeyEvent::SelectCandidate(index) => return self.select(index),
            KeyEvent::Char(digit @ '1'..='9') if utility_mode.is_none() => {
                return self.select(digit as usize - '1' as usize);
            }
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
            KeyEvent::Char(ch) if utility_mode.is_none() => {
                let Some(punctuation) = self.punctuation(ch) else {
                    return KeyOutcome::Unhandled;
                };
                let text = self.quotes.insert(punctuation);
                return self.finish_preedit(Some(text));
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
        if candidate.match_kind == MatchKind::ShortcutCategory {
            self.input.clear();
            self.input.push_str(&candidate.code);
            self.refresh();
            return KeyOutcome::Handled;
        }
        self.confirmed.push(candidate);
        if self.confirmed_end() == self.input.len() {
            if !self.sensitive
                && self.learning.is_some()
                && let EngineDictionary::Pinyin { dictionary, .. } = self.dictionary.as_ref()
            {
                self.selected_candidates.extend(
                    self.confirmed
                        .iter()
                        .filter(|candidate| {
                            matches!(candidate.match_kind, MatchKind::Exact | MatchKind::Partial)
                        })
                        .cloned(),
                );
                if self.selected_candidates.len() == self.confirmed.len() {
                    self.personal_phrase = new_personal_phrase(
                        &self.selected_candidates,
                        dictionary,
                        self.personal.as_deref(),
                    );
                }
            }
            return self.finish_preedit(None);
        }
        self.refresh();
        KeyOutcome::Handled
    }

    /// Commit confirmed segments followed by the remaining input, without selecting a candidate.
    pub fn commit_preedit(&mut self) -> KeyOutcome {
        self.clear_selection_feedback();
        self.finish_preedit(None)
    }

    fn finish_preedit(&mut self, punctuation: Option<&str>) -> KeyOutcome {
        if self.input.is_empty() && punctuation.is_none() {
            return KeyOutcome::Unhandled;
        }
        let mut text = String::new();
        for candidate in &self.confirmed {
            text.push_str(&candidate.text);
        }
        let remaining = &self.input[self.confirmed_end()..];
        let candidate = self.menu.selected().filter(|candidate| {
            punctuation.is_some()
                && candidate.input_range.end == self.input.len()
                && candidate.match_kind != MatchKind::ShortcutCategory
        });
        text.push_str(candidate.map_or(remaining, |candidate| candidate.text.as_ref()));
        text.push_str(punctuation.unwrap_or_default());
        self.clear();
        KeyOutcome::Commit(text)
    }

    fn punctuation(&self, key: char) -> Option<Punctuation> {
        if self.sensitive || !matches!(self.dictionary.as_ref(), EngineDictionary::Pinyin { .. }) {
            return None;
        }
        // During composition the apostrophe belongs to the pinyin spelling.
        if key == '\'' && !self.input.is_empty() {
            return None;
        }
        Punctuation::from_key(key)
    }

    fn can_use_utility(&self) -> bool {
        !self.sensitive
            && self.confirmed.is_empty()
            && matches!(self.dictionary.as_ref(), EngineDictionary::Pinyin { dictionary, .. }
                if dictionary.uses_full_pinyin(self.pinyin_layout))
    }

    fn utility_mode(&self) -> Option<Mode> {
        self.can_use_utility()
            .then(|| Mode::for_input(&self.input))
            .flatten()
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

    fn extends_spelling(&self, key: char) -> bool {
        key.is_ascii_lowercase() || (key == '\'' && self.accepts_separator())
    }

    fn refresh(&mut self) {
        if let Some(mode) = self.utility_mode() {
            self.menu
                .replace(mode.translate(&self.input).into_iter().collect());
            return;
        }
        let start = self.confirmed_end();
        let suffix = &self.input[start..];
        let previous_word = self
            .confirmed
            .last()
            .map(|part| part.text.as_ref())
            .or(self.previous_word.as_deref())
            .filter(|_| !self.sensitive);
        let mut candidates = match self.dictionary.as_ref() {
            EngineDictionary::Table(dictionary) => table::translate(dictionary, suffix),
            EngineDictionary::Pinyin { dictionary, bigram } => {
                let mut candidates = script::translate(
                    dictionary,
                    suffix,
                    self.pinyin_layout,
                    bigram.as_deref(),
                    previous_word,
                );
                if self.mixed_input
                    && dictionary.uses_full_pinyin(self.pinyin_layout)
                    && let Some(candidate) =
                        mixed::translate(dictionary, suffix, bigram.as_deref(), previous_word)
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
            script::prepend_personal_matches(
                dictionary,
                suffix,
                self.pinyin_layout,
                &mut candidates,
            )
        });
        if !self.sensitive
            && let Some(learning) = &self.learning
        {
            let (personal, system) = candidates.split_at_mut(personal_count);
            learning.rank_exact(personal);
            for exact in system.split_mut(|candidate| candidate.match_kind != MatchKind::Exact) {
                learning.rank_exact(exact);
            }
        }
        if let EngineDictionary::Pinyin { dictionary, bigram } = self.dictionary.as_ref() {
            if start == 0 && dictionary.uses_full_pinyin(self.pinyin_layout) {
                shortcut::insert(suffix, &mut candidates);
            }
            if !self.sensitive {
                emoji::insert(&mut candidates, suffix.len(), self.menu.page_size());
            }
            script::add_fallback(
                dictionary,
                suffix,
                self.pinyin_layout,
                bigram.as_deref(),
                previous_word,
                &mut candidates,
            );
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

fn new_personal_phrase(
    parts: &[Candidate],
    system: &PinyinDictionary,
    personal: Option<&PinyinDictionary>,
) -> Option<(String, String)> {
    if parts.len() < 2
        || !parts.iter().all(|part| {
            part.text.chars().all(|ch| {
                matches!(ch, '〇' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}'
                    | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{2ee5f}'
                    | '\u{2f800}'..='\u{2fa1f}' | '\u{30000}'..='\u{3347f}')
            })
        })
    {
        return None;
    }
    let text: String = parts.iter().map(|part| part.text.as_ref()).collect();
    let code = parts
        .iter()
        .map(|part| part.code.as_ref())
        .collect::<Vec<_>>()
        .join(" ");
    if system.contains_phrase(&text, &code)
        || personal.is_some_and(|dictionary| dictionary.contains_phrase(&text, &code))
    {
        return None;
    }
    Some((text, code))
}
