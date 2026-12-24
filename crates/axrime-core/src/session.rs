use std::sync::Arc;

use crate::dict::{PersonalSyllables, PinyinLexicon};
use crate::engine::{EngineDictionary, validate_page_size};
use crate::hangul::HangulComposition;
use crate::japanese;
use crate::menu::Menu;
use crate::punctuation::{Punctuation, Quotes};
use crate::spelling::zhuyin;
use crate::translator::{emoji, mixed, script, shortcut, table, utility::Mode};
use crate::{
    AuxiliaryCodes, Candidate, CandidatePage, EmojiDictionary, Engine, EnglishDictionary,
    GermanDictionary, KeyEvent, KeyOutcome, LearnedFrequencies, MatchKind, PinyinDictionary,
    PinyinLayout, TableDictionary, ZhuyinTones,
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
    hangul: Option<HangulComposition>,
    personal: Option<Arc<PinyinDictionary>>,
    personal_syllables: Option<PersonalSyllables>,
    mixed_input: bool,
    english: Option<Arc<EnglishDictionary>>,
    emoji: Option<Arc<EmojiDictionary>>,
    wubi: Option<Arc<TableDictionary>>,
    zhuyin_tones: Option<Arc<ZhuyinTones>>,
    direct_auxiliary: bool,
    auxiliary: Option<Arc<AuxiliaryCodes>>,
    auxiliary_input: Option<String>,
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
    pub(crate) fn new(engine: &Engine) -> Self {
        let mut session = Self {
            dictionary: engine.dictionary.clone(),
            hangul: matches!(engine.dictionary.as_ref(), EngineDictionary::Korean)
                .then(HangulComposition::default),
            personal: None,
            personal_syllables: None,
            mixed_input: engine.mixed_input,
            english: engine.english.clone(),
            emoji: engine.emoji.clone(),
            wubi: engine.wubi.clone(),
            auxiliary: engine.auxiliary.clone(),
            direct_auxiliary: engine.direct_auxiliary,
            zhuyin_tones: engine.zhuyin_tones.clone(),
            auxiliary_input: None,
            pinyin_layout: engine.pinyin_layout,
            input: String::new(),
            previous_word: None,
            learning: None,
            sensitive: false,
            selected_candidates: Vec::new(),
            personal_phrase: None,
            confirmed: Vec::new(),
            preedit: String::new(),
            menu: Menu::new(engine.page_size),
            quotes: Quotes::default(),
        };
        session.set_personal_dictionary(engine.personal.clone());
        session
    }

    pub fn view(&self) -> SessionView<'_> {
        if let Some(hangul) = &self.hangul {
            return SessionView {
                preedit: hangul.preedit(),
                caret_byte: hangul.preedit().len(),
                page: None,
            };
        }
        let preedit = if self.confirmed.is_empty()
            && self.auxiliary_input.is_none()
            && !self.uses_zhuyin()
            && !self.uses_japanese()
        {
            &self.input
        } else {
            &self.preedit
        };
        SessionView {
            preedit,
            caret_byte: preedit.len(),
            page: self.menu.page().map(|mut page| {
                page.number_keys &= !self.uses_zhuyin();
                page
            }),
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
        if matches!((&self.personal, &dictionary), (Some(old), Some(new)) if Arc::ptr_eq(old, new))
        {
            return;
        }
        self.personal = dictionary;
        self.update_personal_syllables();
    }

    /// Switch the system dictionary between compositions, preserving session settings and state.
    pub fn set_dictionary_from(&mut self, engine: &Engine) {
        if self.input.is_empty()
            && self
                .hangul
                .as_ref()
                .is_none_or(|hangul| hangul.preedit().is_empty())
        {
            if !Arc::ptr_eq(&self.dictionary, &engine.dictionary) {
                self.dictionary = Arc::clone(&engine.dictionary);
                self.hangul = matches!(engine.dictionary.as_ref(), EngineDictionary::Korean)
                    .then(HangulComposition::default);
                self.update_personal_syllables();
            }
            self.mixed_input = engine.mixed_input;
            self.english.clone_from(&engine.english);
            self.emoji.clone_from(&engine.emoji);
            self.wubi.clone_from(&engine.wubi);
            self.auxiliary.clone_from(&engine.auxiliary);
            self.direct_auxiliary = engine.direct_auxiliary;
            self.zhuyin_tones.clone_from(&engine.zhuyin_tones);
        }
    }

    fn update_personal_syllables(&mut self) {
        self.personal_syllables = match (self.dictionary.as_ref(), self.personal.as_deref()) {
            (EngineDictionary::Pinyin { dictionary, .. }, Some(personal)) => {
                Some(PersonalSyllables::new(dictionary, personal))
            }
            _ => None,
        };
    }

    fn lexicon<'a>(&'a self, system: &'a PinyinDictionary) -> PinyinLexicon<'a> {
        PinyinLexicon {
            system,
            personal: self
                .personal
                .as_deref()
                .zip(self.personal_syllables.as_ref()),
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
        if self.uses_japanese() {
            return self.extends_spelling(ch)
                || (!self.input.is_empty() && matches!(ch, ' '..='~'));
        }
        if let Some(hangul) = &self.hangul {
            return !self.sensitive
                && (HangulComposition::accepts_letter(ch)
                    || (!hangul.preedit().is_empty() && (ch.is_ascii_graphic() || ch == ' ')));
        }
        if self.uses_german() {
            return self.extends_spelling(ch) || (!self.input.is_empty() && german_delimiter(ch));
        }
        if let Some(code) = &self.auxiliary_input {
            return ch.is_ascii_lowercase()
                || ch == ' '
                || (matches!(ch, '1'..='9') && self.menu.page().is_some())
                || (matches!(ch, '-' | '=')
                    && self.menu.page().is_some_and(|page| page.is_paginated()))
                || (ch == ';' && code.is_empty());
        }
        if self.accepts_utility_input(ch) {
            return true;
        }
        self.utility_mode().is_none()
            && (self.extends_spelling(ch)
                || self.starts_auxiliary(ch)
                || match ch {
                    '1'..='9' => !self.uses_zhuyin() && self.menu.page().is_some(),
                    '-' | '=' => self.menu.page().is_some_and(|page| page.is_paginated()),
                    ' ' => !self.input.is_empty(),
                    _ => self.punctuation(ch).is_some(),
                })
    }

    /// Whether this character would be consumed as punctuation in the current session.
    pub fn accepts_punctuation(&self, key: char) -> bool {
        self.utility_mode().is_none()
            && !self.accepts_utility_input(key)
            && self.auxiliary_input.is_none()
            && !self.starts_auxiliary(key)
            && !self.extends_spelling(key)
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
            && matches!(key, KeyEvent::Char(ch) if self.extends_spelling(ch))
            && let Some(size) = page_size().filter(|size| validate_page_size(*size).is_ok())
        {
            self.menu.set_page_size(size);
        }
        self.process_key(key)
    }

    fn starts_auxiliary(&self, key: char) -> bool {
        key == ';'
            && !(self.uses_zhuyin() || self.uses_direct_auxiliary())
            && self.auxiliary.is_some()
            && self.input.len() > self.confirmed_end()
            && matches!(self.dictionary.as_ref(), EngineDictionary::Pinyin { .. })
            && !self.accepts_double_pinyin_semicolon()
    }

    fn edit_auxiliary(&mut self, key: KeyEvent) -> Option<KeyOutcome> {
        if let Some(code) = &mut self.auxiliary_input {
            match key {
                KeyEvent::Char(ch) if ch.is_ascii_lowercase() => code.push(ch),
                KeyEvent::Escape => self.auxiliary_input = None,
                KeyEvent::Backspace => {
                    if code.pop().is_none() {
                        self.auxiliary_input = None;
                    }
                }
                KeyEvent::Char(';') if code.is_empty() => self.auxiliary_input = None,
                KeyEvent::Space | KeyEvent::Char(' ') if self.menu.selected().is_none() => {
                    return Some(KeyOutcome::Handled);
                }
                KeyEvent::Char(ch) if !ch.is_ascii_digit() && !matches!(ch, ' ' | '-' | '=') => {
                    return Some(KeyOutcome::Unhandled);
                }
                _ => return None,
            }
        } else if let KeyEvent::Char(ch) = key
            && self.utility_mode().is_none()
            && self.starts_auxiliary(ch)
        {
            self.auxiliary_input = Some(String::new());
        } else {
            return None;
        }
        self.refresh();
        Some(KeyOutcome::Handled)
    }

    pub fn process_key(&mut self, key: KeyEvent) -> KeyOutcome {
        self.clear_selection_feedback();
        if self.uses_japanese() {
            return self.process_japanese_key(key);
        }
        if let Some(hangul) = &mut self.hangul {
            return if self.sensitive {
                KeyOutcome::Unhandled
            } else {
                hangul.process_key(key)
            };
        }
        let key = if let KeyEvent::KeypadDigit(digit) = key {
            match (self.uses_zhuyin(), digit) {
                (true, 1..=9) => KeyEvent::SelectCandidate(usize::from(digit - 1)),
                (false, 0..=9) => KeyEvent::Char(char::from(b'0' + digit)),
                _ => return KeyOutcome::Unhandled,
            }
        } else {
            key
        };
        if (self.auxiliary.is_some() || self.auxiliary_input.is_some())
            && let Some(outcome) = self.edit_auxiliary(key)
        {
            return outcome;
        }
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
            KeyEvent::Enter if self.uses_zhuyin() => {
                return self.menu.selected().cloned().map_or_else(
                    || KeyOutcome::Unhandled,
                    |candidate| self.confirm(candidate),
                );
            }
            KeyEvent::Enter => return self.commit_preedit(),
            KeyEvent::Space | KeyEvent::Char(' ') if self.accepts_zhuyin_tone(b' ') => {
                self.input.push(' ');
                self.refresh();
            }
            KeyEvent::Space | KeyEvent::Char(' ') if !self.input.is_empty() => {
                if self.uses_german() {
                    return self.finish_preedit(Some(" "));
                }
                return match self.menu.selected().cloned() {
                    Some(candidate) => self.confirm(candidate),
                    None if self.uses_direct_auxiliary() && self.input.contains('/') => {
                        KeyOutcome::Handled
                    }
                    None => self.commit_preedit(),
                };
            }
            KeyEvent::SelectCandidate(index) => return self.select(index),
            KeyEvent::Char(digit @ '1'..='9')
                if utility_mode.is_none()
                    && !self.uses_zhuyin()
                    && (!self.uses_german()
                        || self.menu.page().is_some_and(|page| {
                            usize::from(digit as u8 - b'1') < page.candidates.len()
                        })) =>
            {
                return self.select(digit as usize - '1' as usize);
            }
            KeyEvent::Up | KeyEvent::Down if self.menu.selected().is_some() => {
                self.menu.move_selection(key == KeyEvent::Down);
            }
            KeyEvent::PageUp | KeyEvent::PageDown if self.menu.selected().is_some() => {
                self.menu.move_page(key == KeyEvent::PageDown);
            }
            KeyEvent::Char(ch @ ('-' | '='))
                if !self.uses_german()
                    && self.menu.page().is_some_and(|page| page.is_paginated()) =>
            {
                self.menu.move_page(ch == '=');
            }
            KeyEvent::Char(ch) if utility_mode.is_none() => {
                if self.uses_german() && !self.input.is_empty() && german_delimiter(ch) {
                    return self.finish_preedit(Some(ch.encode_utf8(&mut [0; 4])));
                }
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

    fn process_japanese_key(&mut self, key: KeyEvent) -> KeyOutcome {
        if self.sensitive {
            return KeyOutcome::Unhandled;
        }
        let key = match key {
            KeyEvent::KeypadDigit(digit @ 0..=9) => KeyEvent::Char(char::from(b'0' + digit)),
            key => key,
        };
        match key {
            KeyEvent::Char(ch) if japanese::accepts_key(ch) => {
                let commit = self
                    .menu
                    .selected()
                    .map(|candidate| candidate.text.to_string());
                if commit.is_some() {
                    self.clear();
                }
                self.input.push(ch);
                self.update_japanese_preedit();
                if let Some(text) = commit {
                    return KeyOutcome::Commit(text);
                }
            }
            KeyEvent::Backspace if !self.input.is_empty() => {
                self.input.pop();
                self.update_japanese_preedit();
            }
            KeyEvent::Escape if self.menu.selected().is_some() => self.update_japanese_preedit(),
            KeyEvent::Escape if !self.input.is_empty() => self.clear(),
            KeyEvent::Space | KeyEvent::Char(' ') if !self.input.is_empty() => {
                if let Some(page) = self.menu.page() {
                    if page.is_last && page.selected_index + 1 == page.candidates.len() {
                        self.menu.select_nearest(0);
                    } else {
                        self.menu.move_selection(true);
                    }
                } else {
                    let EngineDictionary::Japanese(dictionary) = self.dictionary.as_ref() else {
                        unreachable!("Japanese keys require a Japanese engine");
                    };
                    let reading = japanese::reading(&self.input, true);
                    let candidates =
                        japanese::candidates(dictionary.as_ref(), &reading, self.input.len());
                    if candidates.is_empty() {
                        return self.finish_japanese(Some(' '));
                    }
                    self.preedit = reading;
                    self.menu.replace(candidates);
                }
            }
            KeyEvent::Enter => return self.finish_japanese(None),
            KeyEvent::SelectCandidate(index) => return self.select(index),
            KeyEvent::Char(ch @ '1'..='9') if self.menu.selected().is_some() => {
                return self.select(usize::from(ch as u8 - b'1'));
            }
            KeyEvent::Up | KeyEvent::Down if self.menu.selected().is_some() => {
                self.menu.move_selection(key == KeyEvent::Down);
            }
            KeyEvent::PageUp | KeyEvent::PageDown if self.menu.selected().is_some() => {
                self.menu.move_page(key == KeyEvent::PageDown);
            }
            KeyEvent::Char(ch @ '!'..='~') if !self.input.is_empty() => {
                return self.finish_japanese(Some(ch));
            }
            _ => return KeyOutcome::Unhandled,
        }
        KeyOutcome::Handled
    }

    fn update_japanese_preedit(&mut self) {
        self.preedit = japanese::reading(&self.input, false);
        self.menu.replace(Vec::new());
    }

    fn finish_japanese(&mut self, suffix: Option<char>) -> KeyOutcome {
        if self.input.is_empty() {
            return KeyOutcome::Unhandled;
        }
        let mut text = self.menu.selected().map_or_else(
            || japanese::reading(&self.input, true),
            |candidate| candidate.text.to_string(),
        );
        text.extend(suffix);
        self.clear();
        KeyOutcome::Commit(text)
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
        self.auxiliary_input = None;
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
        if let Some(hangul) = &mut self.hangul {
            return hangul.commit(None);
        }
        if self.uses_japanese() && !self.input.is_empty() {
            let reading = japanese::reading(&self.input, true);
            self.clear();
            return KeyOutcome::Commit(reading);
        }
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
                && !self.uses_german()
                && candidate.input_range.end == self.input.len()
                && candidate.match_kind != MatchKind::ShortcutCategory
        });
        if let Some(candidate) = candidate {
            text.push_str(&candidate.text);
        } else if self.uses_zhuyin() {
            zhuyin::append_display(&mut text, remaining);
        } else {
            text.push_str(remaining);
        }
        if let Some(code) = &self.auxiliary_input
            && punctuation.is_none()
        {
            text.push(';');
            text.push_str(code);
        }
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
            && self.wubi.is_none()
            && matches!(self.dictionary.as_ref(), EngineDictionary::Pinyin { dictionary, .. }
                if dictionary.uses_full_pinyin(self.pinyin_layout))
    }

    fn utility_mode(&self) -> Option<Mode> {
        self.can_use_utility()
            .then(|| Mode::for_input(&self.input))
            .flatten()
    }

    fn clear(&mut self) {
        if let Some(hangul) = &mut self.hangul {
            hangul.clear();
        }
        self.input.clear();
        self.auxiliary_input = None;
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

    fn uses_zhuyin(&self) -> bool {
        self.pinyin_layout == PinyinLayout::Zhuyin
            && matches!(self.dictionary.as_ref(), EngineDictionary::Pinyin { .. })
    }

    fn accepts_zhuyin_tone(&self, key: u8) -> bool {
        if !self.uses_zhuyin() || zhuyin::tone(key).is_none() {
            return false;
        }
        let suffix = &self.input[self.confirmed_end()..];
        let EngineDictionary::Pinyin { dictionary, .. } = self.dictionary.as_ref() else {
            return false;
        };
        suffix
            .as_bytes()
            .last()
            .is_some_and(|&last| zhuyin::tone(last).is_none())
            && self
                .lexicon(dictionary)
                .syllables()
                .graph(suffix, self.pinyin_layout, false)
                .iter()
                .flatten()
                .any(|edge| edge.end == suffix.len())
    }

    /// Whether a key in an idle session could start a composition after changing the layout.
    pub fn may_start_composition(&self, key: KeyEvent) -> bool {
        if self.uses_japanese() {
            return self.input.is_empty()
                && matches!(key, KeyEvent::Char(ch) if self.extends_spelling(ch));
        }
        if let Some(hangul) = &self.hangul {
            return !self.sensitive
                && hangul.preedit().is_empty()
                && matches!(key, KeyEvent::Char(ch) if HangulComposition::accepts_letter(ch));
        }
        self.input.is_empty()
            && matches!(key, KeyEvent::Char(ch) if if self.uses_german() {
                !self.sensitive && GermanDictionary::accepts_letter(ch)
            } else { ch.is_ascii_lowercase() || zhuyin::is_symbol(ch) })
    }

    pub fn accepts_keypad_digit(&self, digit: u8) -> bool {
        digit <= 9
            && if self.uses_zhuyin() {
                digit != 0 && self.view().page.is_some()
            } else {
                self.accepts_char(char::from(b'0' + digit))
            }
    }

    fn uses_direct_auxiliary(&self) -> bool {
        self.direct_auxiliary
            && self.pinyin_layout.is_double_pinyin()
            && self.auxiliary.is_some()
            && matches!(self.dictionary.as_ref(), EngineDictionary::Pinyin { .. })
    }

    fn accepts_auxiliary_gather(&self) -> bool {
        if !self.uses_direct_auxiliary() {
            return false;
        }
        let suffix = &self.input[self.confirmed_end()..];
        let Some(start) = suffix.len().checked_sub(4) else {
            return false;
        };
        if !suffix.as_bytes()[start + 2..]
            .iter()
            .all(u8::is_ascii_lowercase)
        {
            return false;
        }
        let (prefix, locked) = suffix.split_at(start);
        let EngineDictionary::Pinyin { dictionary, .. } = self.dictionary.as_ref() else {
            return false;
        };
        let codes = self.auxiliary.as_deref().expect("auxiliary codes enabled");
        let mut probe = String::with_capacity(suffix.len() + 1);
        probe.push_str(prefix);
        probe.push_str(locked);
        probe.push('/');
        self.lexicon(dictionary)
            .syllables()
            .direct_graph(&probe, self.pinyin_layout, codes)
            .is_some_and(|graph| {
                graph.edges[start]
                    .iter()
                    .any(|edge| edge.spelling.end == probe.len())
            })
    }

    fn extends_spelling(&self, key: char) -> bool {
        if self.uses_japanese() {
            return !self.sensitive && japanese::accepts_key(key);
        }
        if self.uses_german() {
            return !self.sensitive && GermanDictionary::accepts_letter(key);
        }
        if self.uses_zhuyin() {
            return zhuyin::is_symbol(key)
                || (key != ' ' && key.is_ascii() && self.accepts_zhuyin_tone(key as u8));
        }
        key.is_ascii_lowercase()
            || (key == '\'' && self.accepts_separator())
            || (key == ';' && self.accepts_double_pinyin_semicolon())
            || (key == '/' && self.accepts_auxiliary_gather())
    }

    fn uses_german(&self) -> bool {
        matches!(self.dictionary.as_ref(), EngineDictionary::German(_))
    }

    fn uses_japanese(&self) -> bool {
        matches!(self.dictionary.as_ref(), EngineDictionary::Japanese(_))
    }

    fn accepts_double_pinyin_semicolon(&self) -> bool {
        if !self.pinyin_layout.uses_semicolon() {
            return false;
        }
        let EngineDictionary::Pinyin { dictionary, .. } = self.dictionary.as_ref() else {
            return false;
        };
        let suffix = &self.input[self.confirmed_end()..];
        let Some((&initial, prefix)) = suffix.as_bytes().split_last() else {
            return false;
        };
        if !b"bdjlmnpqtxy".contains(&initial) {
            return false;
        }
        let syllables = self.lexicon(dictionary).syllables();
        prefix.is_empty()
            || (!suffix.contains('/')
                && syllables
                    .graph(&suffix[..prefix.len()], self.pinyin_layout, false)
                    .iter()
                    .flatten()
                    .any(|edge| edge.end == prefix.len()))
            || (self.uses_direct_auxiliary()
                && self
                    .auxiliary
                    .as_deref()
                    .and_then(|codes| {
                        syllables.direct_graph(&suffix[..prefix.len()], self.pinyin_layout, codes)
                    })
                    .is_some_and(|graph| {
                        graph
                            .edges
                            .iter()
                            .flatten()
                            .any(|edge| edge.spelling.end == prefix.len())
                    }))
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
        let locked_auxiliary = self.uses_direct_auxiliary() && suffix.contains('/');
        let mut candidates = match self.dictionary.as_ref() {
            EngineDictionary::Table(dictionary) => table::translate(dictionary, suffix),
            EngineDictionary::German(dictionary) => table::translate_german(dictionary, suffix),
            EngineDictionary::Korean | EngineDictionary::Japanese(_) => Vec::new(),
            EngineDictionary::Pinyin { .. } if locked_auxiliary => Vec::new(),
            EngineDictionary::Pinyin { dictionary, bigram } => {
                let lexicon = self.lexicon(dictionary);
                let mut candidates = script::translate(
                    lexicon,
                    suffix,
                    self.pinyin_layout,
                    bigram.as_deref(),
                    previous_word,
                );
                if self.mixed_input && dictionary.uses_full_pinyin(self.pinyin_layout) {
                    if let Some(english) = &self.english {
                        mixed::merge_english(english, suffix, &mut candidates);
                    }
                    if let Some(candidate) = mixed::translate(
                        lexicon,
                        self.english.as_deref(),
                        suffix,
                        bigram.as_deref(),
                        previous_word,
                    ) {
                        let exact = candidates
                            .partition_point(|candidate| candidate.match_kind == MatchKind::Exact);
                        if !candidates.iter().any(|existing| {
                            existing.input_range == candidate.input_range
                                && existing.text == candidate.text
                        }) {
                            candidates.insert(exact, candidate);
                        }
                    }
                }
                candidates
            }
        };
        self.rank_learned(&mut candidates);
        if let EngineDictionary::Pinyin { dictionary, bigram } = self.dictionary.as_ref() {
            let lexicon = self.lexicon(dictionary);
            if start == 0 && dictionary.uses_full_pinyin(self.pinyin_layout) {
                shortcut::insert(suffix, &mut candidates);
            }
            if !locked_auxiliary {
                script::add_fallback(
                    lexicon,
                    suffix,
                    self.pinyin_layout,
                    bigram.as_deref(),
                    previous_word,
                    &mut candidates,
                );
            }
            if self.uses_direct_auxiliary() && suffix.len() >= 3 {
                let codes = self.auxiliary.as_deref().expect("auxiliary codes enabled");
                let mut direct = script::translate_direct(
                    lexicon,
                    suffix,
                    self.pinyin_layout,
                    codes,
                    bigram.as_deref(),
                    previous_word,
                );
                self.rank_learned(&mut direct);
                if locked_auxiliary {
                    candidates = direct;
                } else {
                    script::merge_direct(&mut candidates, direct, suffix.len());
                }
            }
        }
        if let Some(wubi) = &self.wubi
            && !self.uses_zhuyin()
            && matches!(self.dictionary.as_ref(), EngineDictionary::Pinyin { .. })
        {
            table::merge_wubi(wubi, suffix, &mut candidates);
        }
        if let (Some(auxiliary), Some(code)) = (&self.auxiliary, &self.auxiliary_input)
            && !code.is_empty()
        {
            auxiliary.filter(&mut candidates, code, suffix.len());
        }
        if !self.sensitive
            && let EngineDictionary::Pinyin { dictionary, .. } = self.dictionary.as_ref()
        {
            let full_pinyin = dictionary.uses_full_pinyin(self.pinyin_layout);
            emoji::insert(
                &mut candidates,
                suffix,
                self.menu.page_size(),
                self.emoji.as_deref(),
                full_pinyin,
            );
            if full_pinyin && !locked_auxiliary && self.auxiliary_input.is_none() {
                script::insert_phrase_extensions(dictionary, suffix, &mut candidates);
            }
        }
        let uses_zhuyin = self.uses_zhuyin();
        self.preedit.clear();
        if uses_zhuyin || !self.confirmed.is_empty() || self.auxiliary_input.is_some() {
            for part in &self.confirmed {
                self.preedit.push_str(&part.text);
            }
            if uses_zhuyin {
                if let Some(tones) = &self.zhuyin_tones {
                    tones.rank(&mut candidates, suffix);
                }
                for candidate in &mut candidates {
                    if candidate.match_kind == MatchKind::Literal {
                        let mut display = String::new();
                        zhuyin::append_display(&mut display, &candidate.text);
                        candidate.text = display.into();
                    }
                }
                zhuyin::append_display(&mut self.preedit, suffix);
            } else {
                self.preedit.push_str(suffix);
            }
            if let Some(code) = &self.auxiliary_input {
                self.preedit.push(';');
                self.preedit.push_str(code);
            }
            for candidate in &mut candidates {
                candidate.input_range.start += start;
                candidate.input_range.end += start;
            }
        }
        self.menu.replace(candidates);
    }

    fn rank_learned(&self, candidates: &mut [Candidate]) {
        if !self.sensitive
            && let Some(learning) = &self.learning
        {
            let personal_count = match self.dictionary.as_ref() {
                EngineDictionary::Pinyin { dictionary, .. } => {
                    self.lexicon(dictionary).personal_exact_count(candidates)
                }
                EngineDictionary::Table(_)
                | EngineDictionary::German(_)
                | EngineDictionary::Korean
                | EngineDictionary::Japanese(_) => 0,
            };
            let (personal, system) = candidates.split_at_mut(personal_count);
            learning.rank_exact(personal);
            for exact in system.split_mut(|candidate| candidate.match_kind != MatchKind::Exact) {
                learning.rank_exact(exact);
            }
        }
    }
}

fn german_delimiter(ch: char) -> bool {
    ch.is_ascii_punctuation()
        || ch.is_ascii_digit()
        || ch == ' '
        || matches!(
            ch,
            '„' | '“' | '”' | '‚' | '‘' | '’' | '«' | '»' | '…' | '–' | '—' | '€'
        )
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
