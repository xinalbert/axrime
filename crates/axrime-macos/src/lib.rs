//! Private bridge between the AppKit input method and the Rust crates.

#![cfg(target_os = "macos")]

mod panel;

use std::sync::{Arc, OnceLock};
use std::{fs, io};

use axrime_config::{Appearance, DEFAULT_CANDIDATE_COUNT, SettingsStore};
use axrime_core::{Engine, KeyEvent, KeyOutcome, PersonalDictionary, PinyinDictionary, Session};

static ENGINE: OnceLock<Result<Engine, String>> = OnceLock::new();

fn load_dictionary(settings: Option<&SettingsStore>) -> Result<PinyinDictionary, String> {
    if let Some(settings) = settings {
        let path = settings.pinyin_dictionary_path();
        match fs::read_to_string(&path) {
            Ok(source) => match PinyinDictionary::parse(&source) {
                Ok(dictionary) if !dictionary.is_empty() => return Ok(dictionary),
                Ok(_) => eprintln!("AxRime: {}: dictionary has no entries", path.display()),
                Err(error) => eprintln!("AxRime: {}: {error}", path.display()),
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => eprintln!("AxRime: {}: {error}", path.display()),
        }
    }
    PinyinDictionary::parse(include_str!(
        "../../axrime-core/tests/fixtures/mini_pinyin.dict.yaml"
    ))
    .map_err(|error| error.to_string())
}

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
    let settings = SettingsStore::for_user().ok();
    let engine = ENGINE.get_or_init(|| {
        let dictionary = load_dictionary(settings.as_ref())?;
        let personal = settings
            .as_ref()
            .map_or_else(PersonalDictionary::default, |store| {
                store.personal_dictionary().unwrap_or_else(|error| {
                    eprintln!("AxRime: {error}");
                    PersonalDictionary::default()
                })
            });
        Engine::new_pinyin(dictionary, DEFAULT_CANDIDATE_COUNT)
            .map_err(|error| error.to_string())?
            .with_personal_dictionary(personal)
            .map(Engine::with_mixed_input)
            .map_err(|error| error.to_string())
    });
    match engine {
        Ok(engine) => Box::into_raw(Box::new(InputSession {
            session: engine.new_session(),
            settings,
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
    let Some(ch) = char::from_u32(scalar) else {
        return false;
    };
    let key = match ch {
        '\x08' | '\x7f' => KeyEvent::Backspace,
        '\x1b' => KeyEvent::Escape,
        '\r' | '\x03' => KeyEvent::Enter,
        ' ' => KeyEvent::Space,
        '\u{f700}' => KeyEvent::Up,
        '\u{f701}' => KeyEvent::Down,
        '\u{f72c}' => KeyEvent::PageUp,
        '\u{f72d}' => KeyEvent::PageDown,
        _ => KeyEvent::Char(ch),
    };
    process_key(session, key)
}

#[unsafe(no_mangle)]
extern "C" fn axrime_session_accepts_utility_input(session: &InputSession, scalar: u32) -> bool {
    char::from_u32(scalar).is_some_and(|ch| session.session.accepts_utility_input(ch))
}

fn process_key(session: &mut InputSession, key: KeyEvent) -> bool {
    session.commit.clear();
    let settings = session.settings.as_ref();
    let first_key =
        session.session.view().preedit.is_empty() && matches!(key, KeyEvent::Char('a'..='z'));
    let current = first_key.then(|| settings?.read().ok()).flatten();
    if first_key {
        let learning = current
            .filter(|settings| settings.input.learn_from_selection)
            .and_then(|_| settings?.learned_frequencies().ok())
            .map(Arc::new);
        session.session.set_learning(learning);
        if let Some(settings) = current {
            session.appearance = settings.appearance;
        }
    }
    match session.session.process_key_with_page_size(key, || {
        current.map(|settings| settings.input.candidate_count)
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
extern "C" fn axrime_session_reset(session: &mut InputSession) {
    session.commit.clear();
    session.session.reset();
}

#[unsafe(no_mangle)]
extern "C" fn axrime_session_set_sensitive(session: &mut InputSession, sensitive: bool) {
    session.session.set_sensitive(sensitive);
}

#[unsafe(no_mangle)]
extern "C" fn axrime_session_finish_selection(session: &mut InputSession, sensitive: bool) {
    let candidates = session.session.take_selected_candidates();
    if !sensitive
        && let Some(settings) = &session.settings
        && settings.record_selections(&candidates).is_err()
    {
        eprintln!("AxRime: could not save learned frequencies");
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
