//! Private bridge between the AppKit input method and the Rust crates.

#![cfg(target_os = "macos")]

mod panel;

use std::sync::OnceLock;

use axrime_config::{DEFAULT_CANDIDATE_COUNT, SettingsStore};
use axrime_core::{Engine, KeyEvent, KeyOutcome, PinyinDictionary, Session};

static ENGINE: OnceLock<Result<Engine, String>> = OnceLock::new();

struct InputSession {
    session: Session,
    settings: Option<SettingsStore>,
    commit: String,
}

#[repr(C)]
struct Text {
    bytes: *const u8,
    len: usize,
}

impl Text {
    fn new(text: &str) -> Self {
        Self {
            bytes: text.as_ptr(),
            len: text.len(),
        }
    }
}

#[unsafe(no_mangle)]
extern "C" fn axrime_session_new() -> *mut InputSession {
    let engine = ENGINE.get_or_init(|| {
        let dictionary = PinyinDictionary::parse(include_str!(
            "../../axrime-core/tests/fixtures/mini_pinyin.dict.yaml"
        ))
        .map_err(|error| error.to_string())?;
        Engine::new_pinyin(dictionary, DEFAULT_CANDIDATE_COUNT).map_err(|error| error.to_string())
    });
    match engine {
        Ok(engine) => Box::into_raw(Box::new(InputSession {
            session: engine.new_session(),
            settings: SettingsStore::for_user().ok(),
            commit: String::new(),
        })),
        Err(error) => {
            eprintln!("AxRime: {error}");
            std::ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn axrime_session_free(session: *mut InputSession) {
    if !session.is_null() {
        // SAFETY: AppKit holds the sole handle returned by axrime_session_new.
        drop(unsafe { Box::from_raw(session) });
    }
}

#[unsafe(no_mangle)]
extern "C" fn axrime_session_key(session: &mut InputSession, scalar: u32) -> bool {
    session.commit.clear();
    let Some(ch) = char::from_u32(scalar) else {
        return false;
    };
    let key = match ch {
        '\x08' | '\x7f' => KeyEvent::Backspace,
        '\x1b' => KeyEvent::Escape,
        '\r' | '\x03' | ' ' => KeyEvent::Space,
        '\u{f700}' => KeyEvent::Up,
        '\u{f701}' => KeyEvent::Down,
        '\u{f72c}' => KeyEvent::PageUp,
        '\u{f72d}' => KeyEvent::PageDown,
        _ => KeyEvent::Char(ch),
    };
    match session.session.process_key_with_page_size(key, || {
        session
            .settings
            .as_ref()
            .and_then(SettingsStore::candidate_count)
    }) {
        KeyOutcome::Unhandled => false,
        KeyOutcome::Handled => true,
        KeyOutcome::Commit(text) => {
            session.commit = text;
            true
        }
    }
}

#[unsafe(no_mangle)]
extern "C" fn axrime_session_preedit(session: &InputSession) -> Text {
    Text::new(session.session.view().preedit)
}

#[unsafe(no_mangle)]
extern "C" fn axrime_session_commit(session: &InputSession) -> Text {
    Text::new(&session.commit)
}

#[unsafe(no_mangle)]
extern "C" fn axrime_session_panel_height(session: &InputSession) -> f32 {
    session.session.view().page.map_or(0.0, axrime_egui::height)
}
