//! Private bridge between the AppKit input method and the Rust crates.

#![cfg(target_os = "macos")]

mod panel;

use std::sync::OnceLock;

use axrime_config::{Appearance, DEFAULT_CANDIDATE_COUNT, SettingsStore};
use axrime_core::{Engine, KeyEvent, KeyOutcome, PinyinDictionary, Session};

static ENGINE: OnceLock<Result<Engine, String>> = OnceLock::new();

struct InputSession {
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
            appearance: Appearance::default(),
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
        let settings = session.settings.as_ref()?.read().ok()?;
        session.appearance = settings.appearance;
        Some(settings.input.candidate_count)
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
extern "C" fn axrime_session_commit_preedit(session: &mut InputSession) -> bool {
    session.commit.clear();
    if let KeyOutcome::Commit(text) = session.session.commit_preedit() {
        session.commit = text;
        return true;
    }
    false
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
extern "C" fn axrime_session_has_candidates(session: &InputSession) -> bool {
    session.session.view().page.is_some()
}
