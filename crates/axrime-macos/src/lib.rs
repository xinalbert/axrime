//! Private bridge between the AppKit input method and the Rust crates.

#![cfg(target_os = "macos")]

mod dictionary;
mod panel;

use std::sync::{Mutex, OnceLock};

use axrime_config::{Appearance, DEFAULT_CANDIDATE_COUNT, SettingsStore, UserDictionaries};
use axrime_core::{Engine, KeyEvent, KeyOutcome, Session};
use dictionary::{DictionaryEngine, InputMode};

static ENGINE: OnceLock<Result<DictionaryEngine, String>> = OnceLock::new();
static GERMAN_ENGINE: OnceLock<Result<DictionaryEngine, String>> = OnceLock::new();
static JAPANESE_ENGINE: OnceLock<Result<DictionaryEngine, String>> = OnceLock::new();
static KOREAN_ENGINE: OnceLock<Engine> = OnceLock::new();
static USER_DICTIONARIES: Mutex<Option<UserDictionaries>> = Mutex::new(None);

fn with_user_dictionaries<T>(
    store: &SettingsStore,
    apply: impl FnOnce(&mut UserDictionaries) -> T,
) -> T {
    let mut cached = USER_DICTIONARIES
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if cached
        .as_ref()
        .is_none_or(|cache| cache.settings_path() != store.path())
    {
        *cached = Some(UserDictionaries::new(SettingsStore::new(
            store.path().into(),
        )));
    }
    apply(cached.as_mut().expect("initialized user dictionaries"))
}

struct InputSession {
    session: Session,
    engine: Option<&'static DictionaryEngine>,
    mode: Option<InputMode>,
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
    new_session(&ENGINE, InputMode::Pinyin)
}

#[unsafe(no_mangle)]
extern "C" fn axrime_session_new_german() -> *mut InputSession {
    new_session(&GERMAN_ENGINE, InputMode::German)
}

#[unsafe(no_mangle)]
extern "C" fn axrime_session_new_japanese() -> *mut InputSession {
    new_session(&JAPANESE_ENGINE, InputMode::Japanese)
}

#[unsafe(no_mangle)]
extern "C" fn axrime_session_new_korean() -> *mut InputSession {
    let engine = KOREAN_ENGINE.get_or_init(|| {
        Engine::new_korean(DEFAULT_CANDIDATE_COUNT).expect("valid default page size")
    });
    Box::into_raw(Box::new(InputSession {
        session: engine.new_session(),
        engine: None,
        mode: None,
        settings: None,
        appearance: Appearance::default(),
        commit: String::new(),
    }))
}

fn new_session(
    engine: &'static OnceLock<Result<DictionaryEngine, String>>,
    mode: InputMode,
) -> *mut InputSession {
    let settings = SettingsStore::for_user().ok();
    let engine = engine.get_or_init(|| DictionaryEngine::new(settings.as_ref(), mode));
    match engine {
        Ok(engine) => Box::into_raw(Box::new(InputSession {
            session: engine.current().new_session(),
            engine: Some(engine),
            mode: Some(mode),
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
extern "C" fn axrime_redeploy() {
    for engine in [&ENGINE, &GERMAN_ENGINE, &JAPANESE_ENGINE]
        .into_iter()
        .filter_map(|engine| engine.get()?.as_ref().ok())
    {
        engine.redeploy();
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
extern "C" fn axrime_session_keypad_digit(session: &mut InputSession, digit: u8) -> bool {
    process_key(session, KeyEvent::KeypadDigit(digit))
}

#[unsafe(no_mangle)]
extern "C" fn axrime_session_accepts_utility_input(session: &InputSession, scalar: u32) -> bool {
    char::from_u32(scalar).is_some_and(|ch| session.session.accepts_utility_input(ch))
}

fn process_key(session: &mut InputSession, key: KeyEvent) -> bool {
    session.commit.clear();
    let settings = session.settings.as_ref();
    let first_key = session.session.may_start_composition(key);
    let current = first_key.then(|| settings?.read().ok()).flatten();
    if first_key && let Some(engine) = session.engine {
        session.session.set_dictionary_from(&engine.current());
        if session.mode == Some(InputMode::Pinyin)
            && let Some(store) = settings
        {
            with_user_dictionaries(store, |dictionaries| {
                dictionaries.prepare(
                    &mut session.session,
                    current
                        .as_ref()
                        .is_some_and(|settings| settings.input.learn_from_selection),
                );
            });
        }
        if let Some(settings) = &current {
            session.appearance = settings.appearance.clone();
            session
                .session
                .set_pinyin_layout(settings.input.pinyin_layout.into());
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
extern "C" fn axrime_session_delete_candidate(session: &mut InputSession) {
    session.commit.clear();
    if let Some(store) = &session.settings
        && session.session.selected_dictionary_candidate().is_some()
        && let Err(error) = with_user_dictionaries(store, |dictionaries| {
            dictionaries.delete_candidate(
                &mut session.session,
                store
                    .read()
                    .is_ok_and(|settings| settings.input.learn_from_selection),
            )
        })
    {
        eprintln!("AxRime: could not remove candidate from user dictionaries: {error}");
    }
}

#[unsafe(no_mangle)]
extern "C" fn axrime_session_reset(session: &mut InputSession) {
    session.commit.clear();
    session.session.reset();
    session.session.set_learning(None);
}

#[unsafe(no_mangle)]
extern "C" fn axrime_session_set_sensitive(session: &mut InputSession, sensitive: bool) {
    session.session.set_sensitive(sensitive);
}

#[unsafe(no_mangle)]
extern "C" fn axrime_session_finish_selection(session: &mut InputSession, sensitive: bool) {
    if session.mode == Some(InputMode::Pinyin)
        && let Some(store) = &session.settings
        && let Err(error) = with_user_dictionaries(store, |dictionaries| {
            dictionaries.finish_selection(&mut session.session, sensitive)
        })
    {
        eprintln!("AxRime: could not save selection feedback: {error}");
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
