//! Private bridge between the AppKit input method and the Rust crates.

#![cfg(target_os = "macos")]

mod dictionary;
mod panel;

use std::sync::{Arc, Mutex, OnceLock};

use axrime_config::{Appearance, LearningCache, Settings, SettingsStore};
use axrime_core::{KeyEvent, KeyOutcome, LearnedFrequencies, PinyinDictionary, Session};
use dictionary::{DictionaryEngine, FileRevision};

static ENGINE: OnceLock<Result<DictionaryEngine, String>> = OnceLock::new();
static LEARNING: OnceLock<Mutex<LearningCache>> = OnceLock::new();
static PERSONAL: Mutex<PersonalCache> = Mutex::new(PersonalCache {
    path: None,
    revision: None,
    dictionary: None,
});

struct PersonalCache {
    path: Option<std::path::PathBuf>,
    revision: Option<FileRevision>,
    dictionary: Option<Arc<PinyinDictionary>>,
}

impl PersonalCache {
    fn dictionary(&mut self, settings: &SettingsStore) -> Option<Arc<PinyinDictionary>> {
        let path = settings.personal_dictionary_path();
        if self.path.as_ref() != Some(&path) {
            self.path = Some(path.clone());
            self.revision = None;
            self.dictionary = None;
        }
        let revision = match FileRevision::read(&path) {
            Ok(revision) => revision,
            Err(error) => {
                eprintln!("AxRime: {}: {error}", path.display());
                return self.dictionary.clone();
            }
        };
        if self.revision != revision {
            self.revision = revision;
            match settings.personal_dictionary() {
                Ok(dictionary) => {
                    self.dictionary = PinyinDictionary::from_personal(&dictionary).map(Arc::new);
                }
                Err(error) => eprintln!("AxRime: {error}"),
            }
        }
        self.dictionary.clone()
    }
}

fn personal_dictionary(settings: &SettingsStore) -> Option<Arc<PinyinDictionary>> {
    PERSONAL
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .dictionary(settings)
}

fn learning_for(
    store: &SettingsStore,
    settings: Option<&Settings>,
    sensitive: bool,
) -> Option<Arc<LearnedFrequencies>> {
    (!sensitive && settings.is_some_and(|settings| settings.input.learn_from_selection)).then(
        || {
            LEARNING
                .get_or_init(Mutex::default)
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .snapshot(store)
                .unwrap_or_default()
        },
    )
}

struct InputSession {
    session: Session,
    engine: &'static DictionaryEngine,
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
        DictionaryEngine::new(settings.as_ref().map(SettingsStore::pinyin_dictionary_path))
    });
    match engine {
        Ok(engine) => Box::into_raw(Box::new(InputSession {
            session: engine.current().new_session(),
            engine,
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
    if let Some(Ok(engine)) = ENGINE.get() {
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
        session
            .session
            .set_dictionary_from(&session.engine.current());
        session
            .session
            .set_personal_dictionary(settings.and_then(personal_dictionary));
        let learning = settings.and_then(|store| {
            learning_for(store, current.as_ref(), session.session.is_sensitive())
        });
        session.session.set_learning(learning);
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
    let (Some(store), Some(candidate)) = (
        &session.settings,
        session.session.selected_dictionary_candidate(),
    ) else {
        return;
    };
    match store.remove_user_candidate(&candidate.text, &candidate.code) {
        Ok(true) => session.session.refresh_user_candidates(
            personal_dictionary(store),
            learning_for(store, store.read().ok().as_ref(), false),
        ),
        Ok(false) => {}
        Err(error) => {
            eprintln!("AxRime: could not remove candidate from user dictionaries: {error}")
        }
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
    let candidates = session.session.take_selected_candidates();
    let phrase = session.session.take_personal_phrase();
    session.session.set_learning(None);
    if let Some(settings) = session.settings.as_ref().filter(|_| !sensitive) {
        if let Some((text, code)) = phrase
            && let Err(error) = settings.record_personal_phrase(&text, &code)
        {
            eprintln!("AxRime: could not save personal dictionary: {error}");
        }
        if let Err(error) = settings.record_selections(&candidates) {
            eprintln!("AxRime: could not save learned frequencies: {error}");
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
