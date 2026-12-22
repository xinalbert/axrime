#![cfg(target_os = "linux")]

use std::ffi::{CStr, c_char};
use std::sync::OnceLock;

use axrime_config::{Appearance, DEFAULT_CANDIDATE_COUNT, SettingsStore};
use axrime_core::{Engine, KeyEvent, KeyOutcome, PinyinDictionary, Session};
use axrime_egui::SoftwarePanel;

struct Input {
    session: Session,
    settings: Option<SettingsStore>,
    appearance: Appearance,
    commit: String,
}

#[repr(C)]
struct Text {
    bytes: *const u8,
    len: usize,
}

impl From<&str> for Text {
    fn from(text: &str) -> Self {
        Self {
            bytes: text.as_ptr(),
            len: text.len(),
        }
    }
}

#[repr(C)]
struct Frame {
    pixels: *const u8,
    width: u32,
    height: u32,
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_session_new() -> *mut Input {
    static ENGINE: OnceLock<Engine> = OnceLock::new();
    let engine = ENGINE.get_or_init(|| {
        let dictionary = PinyinDictionary::parse(include_str!(
            "../../axrime-core/tests/fixtures/mini_pinyin.dict.yaml"
        ))
        .expect("bundled pinyin dictionary");
        Engine::new_pinyin(dictionary, DEFAULT_CANDIDATE_COUNT).expect("valid page size")
    });
    Box::into_raw(Box::new(Input {
        session: engine.new_session(),
        settings: SettingsStore::for_user().ok(),
        appearance: Appearance::default(),
        commit: String::new(),
    }))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn axrime_linux_session_free(input: *mut Input) {
    // SAFETY: The native frontend owns the handle created by axrime_linux_session_new.
    drop(unsafe { Box::from_raw(input) });
}

fn process(input: &mut Input, key: KeyEvent) -> bool {
    input.commit.clear();
    match input.session.process_key_with_page_size(key, || {
        let settings = input.settings.as_ref()?.read().ok()?;
        input.appearance = settings.appearance;
        Some(settings.input.candidate_count)
    }) {
        KeyOutcome::Unhandled => false,
        KeyOutcome::Handled => true,
        KeyOutcome::Commit(text) => {
            input.commit = text;
            true
        }
    }
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_page_size(input: &Input) -> usize {
    input.session.page_size()
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_key(input: &mut Input, keysym: u32) -> bool {
    let key = match keysym {
        0xff08 => KeyEvent::Backspace,
        0xff1b => KeyEvent::Escape,
        0xff0d | 0xff8d | 0x20 => KeyEvent::Space,
        0xff52 => KeyEvent::Up,
        0xff54 => KeyEvent::Down,
        0xff55 => KeyEvent::PageUp,
        0xff56 => KeyEvent::PageDown,
        0xffb1..=0xffb9 => KeyEvent::Char(char::from(b'1' + (keysym - 0xffb1) as u8)),
        0x21..=0x7e => KeyEvent::Char(char::from(keysym as u8)),
        _ => return false,
    };
    process(input, key)
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_preedit(input: &Input) -> Text {
    input.session.view().preedit.into()
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_commit(input: &Input) -> Text {
    input.commit.as_str().into()
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_candidate(input: &Input, index: usize) -> Text {
    input
        .session
        .view()
        .page
        .and_then(|page| page.candidates.get(index))
        .map_or("", |candidate| candidate.text.as_ref())
        .into()
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_selected(input: &Input) -> usize {
    input.session.view().page.map_or(0, |p| p.selected_index)
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_has_previous(input: &Input) -> bool {
    input.session.view().page.is_some_and(|p| p.number > 0)
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_has_next(input: &Input) -> bool {
    input.session.view().page.is_some_and(|p| !p.is_last)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn axrime_linux_panel_new(locale: *const c_char) -> *mut SoftwarePanel {
    // SAFETY: The Fcitx wrapper supplies a null-terminated language tag.
    let locale = unsafe { CStr::from_ptr(locale) }.to_str().unwrap_or("");
    Box::into_raw(Box::new(SoftwarePanel::new(&[locale])))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn axrime_linux_panel_free(panel: *mut SoftwarePanel) {
    // SAFETY: Fcitx owns the handle returned by axrime_linux_panel_new.
    drop(unsafe { Box::from_raw(panel) });
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_panel_draw(panel: &mut SoftwarePanel, input: &Input) -> Frame {
    if let Some(page) = input.session.view().page {
        panel.draw(page, 1.0, input.appearance, false);
    }
    let ([width, height], pixels) = panel.frame();
    Frame {
        pixels: pixels.as_ptr(),
        width,
        height,
    }
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_panel_click(
    panel: &SoftwarePanel,
    input: &mut Input,
    x: f32,
    y: f32,
) -> bool {
    panel
        .click(x, y)
        .and_then(|action| action.key())
        .is_some_and(|key| process(input, key))
}
