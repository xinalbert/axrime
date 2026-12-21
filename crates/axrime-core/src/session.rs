use std::sync::Arc;

use crate::menu::Menu;
use crate::translator::table;
use crate::{CandidatePage, KeyEvent, KeyOutcome, TableDictionary};

#[derive(Debug, Clone, Copy)]
pub struct SessionView<'a> {
    pub preedit: &'a str,
    /// Byte offset in the displayed preedit string.
    pub caret_byte: usize,
    pub page: Option<CandidatePage<'a>>,
}

pub struct Session {
    dictionary: Arc<TableDictionary>,
    input: String,
    menu: Menu,
}

impl Session {
    pub(crate) fn new(dictionary: Arc<TableDictionary>, page_size: usize) -> Self {
        Self {
            dictionary,
            input: String::new(),
            menu: Menu::new(page_size),
        }
    }

    pub fn view(&self) -> SessionView<'_> {
        SessionView {
            preedit: &self.input,
            caret_byte: self.input.len(),
            page: self.menu.page(),
        }
    }

    pub fn process_key(&mut self, key: KeyEvent) -> KeyOutcome {
        match key {
            KeyEvent::Char(ch @ 'a'..='z') => {
                self.input.push(ch);
                self.refresh_menu();
            }
            KeyEvent::Backspace if !self.input.is_empty() => {
                self.input.pop();
                self.refresh_menu();
            }
            KeyEvent::Escape if !self.input.is_empty() => self.clear(),
            KeyEvent::Space | KeyEvent::Char(' ') if !self.input.is_empty() => {
                let text = match self.menu.selected() {
                    Some(candidate) => candidate.text.to_string(),
                    None => std::mem::take(&mut self.input),
                };
                return self.commit(text);
            }
            KeyEvent::Char(digit @ '1'..='9') => return self.select(digit as usize - '1' as usize),
            KeyEvent::Up | KeyEvent::Down if self.menu.selected().is_some() => {
                self.menu.move_selection(key == KeyEvent::Down);
            }
            KeyEvent::PageUp | KeyEvent::PageDown if self.menu.selected().is_some() => {
                self.menu.move_page(key == KeyEvent::PageDown);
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
        self.commit(candidate.text.to_string())
    }

    fn commit(&mut self, text: String) -> KeyOutcome {
        self.clear();
        KeyOutcome::Commit(text)
    }

    fn clear(&mut self) {
        self.input.clear();
        self.menu.replace(Vec::new());
    }

    fn refresh_menu(&mut self) {
        self.menu
            .replace(table::translate(&self.dictionary, &self.input));
    }
}
