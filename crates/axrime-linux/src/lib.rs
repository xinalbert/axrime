#![cfg(target_os = "linux")]

use std::cell::RefCell;
use std::ffi::{CStr, c_char};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::UnixDatagram;
use std::path::Path;
use std::ptr;
use std::rc::Rc;
use std::sync::Arc;

use axrime_config::{
    Appearance, DEFAULT_CANDIDATE_COUNT, SettingsSnapshot, SettingsStore, UserDictionaries,
    attach_bundled_dictionaries, load_pinyin_dictionary,
};
use axrime_core::{Engine, KeyEvent, KeyOutcome, Session};
use axrime_egui::{PanelFrame, PanelRenderer};

struct InputEngine {
    engine: Engine,
    settings: Option<Arc<SettingsSnapshot>>,
    dictionaries: Option<Rc<RefCell<UserDictionaries>>>,
}

struct Input {
    session: Session,
    settings: Option<Arc<SettingsSnapshot>>,
    dictionaries: Option<Rc<RefCell<UserDictionaries>>>,
    appearance: Appearance,
    learn: bool,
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
struct Pixels {
    pixels: *const u8,
    width: u32,
    height: u32,
}

struct Renderer {
    panel: PanelRenderer,
    ready: UnixDatagram,
}

#[unsafe(no_mangle)]
unsafe extern "C" fn axrime_linux_engine_new(
    dictionary_directory: *const c_char,
) -> *mut InputEngine {
    // Both native callers pass a null-terminated installation path.
    let directory = unsafe { CStr::from_ptr(dictionary_directory) };
    let bundled = Some(Path::new(std::ffi::OsStr::from_bytes(directory.to_bytes())));
    let settings = SettingsSnapshot::for_user();
    let dictionary = load_pinyin_dictionary(None, bundled).expect("bundled pinyin dictionary");
    let engine = Engine::new_pinyin(dictionary, DEFAULT_CANDIDATE_COUNT).expect("valid page size");
    let engine = attach_bundled_dictionaries(engine, bundled);
    let (engine, dictionaries) = match SettingsStore::for_user() {
        Ok(store) => (
            store.attach_input_dictionaries(engine),
            Some(Rc::new(RefCell::new(UserDictionaries::new(store)))),
        ),
        Err(_) => (engine, None),
    };
    Box::into_raw(Box::new(InputEngine {
        engine,
        settings,
        dictionaries,
    }))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn axrime_linux_engine_free(engine: *mut InputEngine) {
    // SAFETY: The native frontend owns the handle created by axrime_linux_engine_new.
    drop(unsafe { Box::from_raw(engine) });
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_session_new(engine: &InputEngine) -> *mut Input {
    Box::into_raw(Box::new(Input {
        session: engine.engine.new_session(),
        settings: engine.settings.clone(),
        dictionaries: engine.dictionaries.clone(),
        appearance: Appearance::default(),
        learn: false,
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
    if input.session.is_sensitive() {
        return false;
    }
    let first_key = input.session.may_start_composition(key);
    let settings = if first_key {
        let settings = input
            .settings
            .as_ref()
            .and_then(|settings| settings.current());
        if let Some(settings) = &settings {
            input.appearance = settings.appearance.clone();
            input.learn = settings.input.learn_from_selection;
            input
                .session
                .set_pinyin_layout(settings.input.pinyin_layout.into());
        }
        if let Some(dictionaries) = &input.dictionaries {
            dictionaries
                .borrow_mut()
                .prepare(&mut input.session, input.learn);
        }
        settings
    } else {
        None
    };
    match input.session.process_key_with_page_size(key, || {
        settings.map(|settings| settings.input.candidate_count)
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
        0xff0d | 0xff8d => KeyEvent::Enter,
        0x20 => KeyEvent::Space,
        0xff52 => KeyEvent::Up,
        0xff54 => KeyEvent::Down,
        0xff55 => KeyEvent::PageUp,
        0xff56 => KeyEvent::PageDown,
        0xffb0..=0xffb9 => KeyEvent::KeypadDigit((keysym - 0xffb0) as u8),
        0xffaa..=0xffaf => {
            let ch = char::from(b"*+,-./"[(keysym - 0xffaa) as usize]);
            if !input.session.accepts_utility_input(ch) {
                return false;
            }
            KeyEvent::Char(ch)
        }
        0x21..=0x7e => KeyEvent::Char(char::from(keysym as u8)),
        _ => return false,
    };
    process(input, key)
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_select(input: &mut Input, index: usize) -> bool {
    process(input, KeyEvent::SelectCandidate(index))
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_number_keys(input: &Input) -> bool {
    input
        .session
        .view()
        .page
        .is_some_and(|page| page.uses_number_keys())
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_reset(input: &mut Input) {
    input.commit.clear();
    input.session.reset();
    input.session.set_learning(None);
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_set_sensitive(input: &mut Input, sensitive: bool) {
    if input.session.is_sensitive() != sensitive {
        axrime_linux_reset(input);
        input.session.set_sensitive(sensitive);
    }
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_finish_selection(input: &mut Input) {
    if input.commit.is_empty() {
        return;
    }
    input.commit.clear();
    if let Some(dictionaries) = &input.dictionaries
        && let Err(error) = dictionaries
            .borrow()
            .finish_selection(&mut input.session, false)
    {
        eprintln!("AxRime: could not save selection feedback: {error}");
    }
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_delete_candidate(input: &mut Input) -> bool {
    let Some(dictionaries) = &input.dictionaries else {
        return false;
    };
    if input.session.selected_dictionary_candidate().is_none() {
        return false;
    }
    input.commit.clear();
    if let Err(error) = dictionaries
        .borrow_mut()
        .delete_candidate(&mut input.session, input.learn)
    {
        eprintln!("AxRime: could not remove candidate from user dictionaries: {error}");
    }
    true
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
unsafe extern "C" fn axrime_linux_panel_new(locale: *const c_char) -> *mut Renderer {
    // SAFETY: The Fcitx wrapper supplies a null-terminated language tag.
    let locale = unsafe { CStr::from_ptr(locale) }.to_string_lossy();
    new_renderer(locale.into_owned())
        .map(|panel| Box::into_raw(Box::new(panel)))
        .unwrap_or(ptr::null_mut())
}

fn new_renderer(locale: String) -> std::io::Result<Renderer> {
    let (ready, notify) = UnixDatagram::pair()?;
    ready.set_nonblocking(true)?;
    notify.set_nonblocking(true)?;
    let panel = PanelRenderer::new(locale, move || {
        // When the socket is full it is already readable by the event loop.
        while notify
            .send(&[1])
            .is_err_and(|error| error.kind() == std::io::ErrorKind::Interrupted)
        {}
    })?;
    Ok(Renderer { panel, ready })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn axrime_linux_panel_free(panel: *mut Renderer) {
    // SAFETY: Fcitx owns the handle returned by axrime_linux_panel_new.
    drop(unsafe { Box::from_raw(panel) });
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_panel_fd(panel: &Renderer) -> std::ffi::c_int {
    panel.ready.as_raw_fd()
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_panel_submit(panel: &Renderer, input: &Input) -> bool {
    input
        .session
        .view()
        .page
        .is_some_and(|page| panel.panel.submit(page, 1.0, &input.appearance))
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_panel_clear(panel: &Renderer) {
    panel.panel.clear();
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_panel_take_frame(panel: &Renderer) -> *mut PanelFrame {
    while panel.ready.recv(&mut [0]).is_ok() {}
    panel
        .panel
        .take_frame()
        .map_or(ptr::null_mut(), |frame| Box::into_raw(Box::new(frame)))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn axrime_linux_frame_free(frame: *mut PanelFrame) {
    // SAFETY: Fcitx owns the frame returned by axrime_linux_panel_take_frame.
    drop(unsafe { Box::from_raw(frame) });
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_frame_pixels(frame: &PanelFrame) -> Pixels {
    let ([width, height], pixels) = frame.pixels();
    Pixels {
        pixels: pixels.as_ptr(),
        width,
        height,
    }
}

#[unsafe(no_mangle)]
extern "C" fn axrime_linux_frame_click(
    frame: &PanelFrame,
    input: &mut Input,
    x: f32,
    y: f32,
) -> bool {
    frame
        .click(x, y)
        .and_then(|action| action.key())
        .is_some_and(|key| process(input, key))
}
