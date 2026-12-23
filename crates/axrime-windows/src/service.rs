use std::cell::{Cell, RefCell};
use std::mem::ManuallyDrop;
use std::ptr;
use std::rc::{Rc, Weak};
use std::sync::{Arc, OnceLock};

use axrime_config::{Appearance, DEFAULT_CANDIDATE_COUNT, SettingsSnapshot};
use axrime_core::{Engine, KeyEvent, KeyOutcome, PinyinDictionary, Session};
use windows::Win32::Foundation::{E_NOINTERFACE, E_POINTER, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::TextServices::*;
use windows_core::{
    BOOL, BSTR, Error, GUID, IUnknown, IUnknownImpl, Interface, Ref, Result, implement,
};

use crate::panel::{Anchor, Panel};
use crate::registration::SERVICE;
use crate::settings::{self, LanguageBar};

type StateRef = Rc<RefCell<State>>;

struct Activation {
    keys: ITfKeystrokeMgr,
    source: ITfSource,
    client: u32,
    cookie: u32,
    _language_bar: Option<LanguageBar>,
}

#[derive(Clone)]
struct Composition {
    context: ITfContext,
    object: ITfComposition,
}

struct State {
    activation: Option<Activation>,
    session: Session,
    settings: Option<Arc<SettingsSnapshot>>,
    appearance: Appearance,
    active: Option<Composition>,
    panel: Option<Rc<Panel>>,
    busy: bool,
}

#[implement(
    ITfTextInputProcessorEx,
    ITfKeyEventSink,
    ITfThreadMgrEventSink,
    ITfFunctionProvider,
    ITfFnConfigure
)]
struct TextService {
    state: StateRef,
}

impl ITfFunctionProvider_Impl for TextService_Impl {
    fn GetType(&self) -> Result<GUID> {
        Ok(SERVICE)
    }

    fn GetDescription(&self) -> Result<BSTR> {
        Ok(settings::label().into())
    }

    fn GetFunction(&self, id: *const GUID, interface: *const GUID) -> Result<IUnknown> {
        let interface =
            unsafe { interface.as_ref() }.ok_or_else(|| Error::from_hresult(E_POINTER))?;
        let id = unsafe { id.as_ref() };
        if *interface == ITfFnConfigure::IID && id.is_none_or(|id| *id == GUID::zeroed()) {
            Ok(self.to_interface::<ITfFnConfigure>().into())
        } else {
            Err(Error::from_hresult(E_NOINTERFACE))
        }
    }
}

impl ITfFunction_Impl for TextService_Impl {
    fn GetDisplayName(&self) -> Result<BSTR> {
        Ok(settings::label().into())
    }
}

impl ITfFnConfigure_Impl for TextService_Impl {
    fn Show(&self, _: HWND, _: u16, _: *const GUID) -> Result<()> {
        settings::launch()
    }
}

pub(crate) fn text_service() -> ITfTextInputProcessorEx {
    static ENGINE: OnceLock<Engine> = OnceLock::new();
    let engine = ENGINE.get_or_init(|| {
        let dictionary = PinyinDictionary::bundled().expect("bundled pinyin dictionary");
        Engine::new_pinyin(dictionary, DEFAULT_CANDIDATE_COUNT).expect("valid page size")
    });

    TextService {
        state: Rc::new(RefCell::new(State {
            activation: None,
            session: engine.new_session(),
            settings: SettingsSnapshot::for_user(),
            appearance: Appearance::default(),
            active: None,
            panel: None,
            busy: false,
        })),
    }
    .into()
}

impl ITfTextInputProcessor_Impl for TextService_Impl {
    fn Activate(&self, manager: Ref<'_, ITfThreadMgr>, client: u32) -> Result<()> {
        self.ActivateEx(manager, client, 0)
    }

    fn Deactivate(&self) -> Result<()> {
        cancel(&self.state);
        let (activation, panel) = {
            let mut state = self.state.borrow_mut();
            (state.activation.take(), state.panel.take())
        };
        drop(panel);
        if let Some(activation) = activation {
            unsafe {
                let keys = activation.keys.UnadviseKeyEventSink(activation.client);
                let source = activation.source.UnadviseSink(activation.cookie);
                keys.and(source)?;
            }
        }
        Ok(())
    }
}

impl ITfTextInputProcessorEx_Impl for TextService_Impl {
    fn ActivateEx(&self, manager: Ref<'_, ITfThreadMgr>, client: u32, flags: u32) -> Result<()> {
        if flags & (TF_TMAE_SECUREMODE | TF_TMAE_COMLESS | TF_TMAE_UIELEMENTENABLEDONLY) != 0 {
            return Ok(());
        }
        let manager = manager.ok()?;
        let source = manager.cast::<ITfSource>()?;
        let keys = manager.cast::<ITfKeystrokeMgr>()?;
        let thread_sink = self.to_interface::<ITfThreadMgrEventSink>();
        let key_sink = self.to_interface::<ITfKeyEventSink>();
        let cookie = unsafe { source.AdviseSink(&ITfThreadMgrEventSink::IID, &thread_sink)? };
        if let Err(error) = unsafe { keys.AdviseKeyEventSink(client, &key_sink, true) } {
            let _ = unsafe { source.UnadviseSink(cookie) };
            return Err(error);
        }
        let weak = Rc::downgrade(&self.state);
        let panel = Panel::new(move |key| {
            if let Some(state) = weak.upgrade() {
                let context = state
                    .borrow()
                    .active
                    .as_ref()
                    .map(|active| active.context.clone());
                if let Some(context) = context {
                    dispatch(&state, &context, key);
                }
            }
        });
        let language_bar = LanguageBar::register(manager).ok();
        let mut state = self.state.borrow_mut();
        state.activation = Some(Activation {
            keys,
            source,
            client,
            cookie,
            _language_bar: language_bar,
        });
        state.panel = panel.map(Rc::new);
        Ok(())
    }
}

impl ITfThreadMgrEventSink_Impl for TextService_Impl {
    fn OnInitDocumentMgr(&self, _: Ref<'_, ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }
    fn OnUninitDocumentMgr(&self, _: Ref<'_, ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }
    fn OnSetFocus(&self, _: Ref<'_, ITfDocumentMgr>, _: Ref<'_, ITfDocumentMgr>) -> Result<()> {
        cancel(&self.state);
        Ok(())
    }
    fn OnPushContext(&self, _: Ref<'_, ITfContext>) -> Result<()> {
        cancel(&self.state);
        Ok(())
    }
    fn OnPopContext(&self, _: Ref<'_, ITfContext>) -> Result<()> {
        cancel(&self.state);
        Ok(())
    }
}

impl ITfKeyEventSink_Impl for TextService_Impl {
    fn OnSetFocus(&self, foreground: BOOL) -> Result<()> {
        if !foreground.as_bool() {
            cancel(&self.state);
        }
        Ok(())
    }

    fn OnTestKeyDown(
        &self,
        context: Ref<'_, ITfContext>,
        key: WPARAM,
        flags: LPARAM,
    ) -> Result<BOOL> {
        let accepts = context
            .as_ref()
            .zip(key_event(key, flags))
            .is_some_and(|(context, key)| {
                accepts_key(&self.state, key) && !keyboard_disabled(context)
            });
        Ok(accepts.into())
    }

    fn OnKeyDown(&self, context: Ref<'_, ITfContext>, key: WPARAM, flags: LPARAM) -> Result<BOOL> {
        let eaten = context
            .as_ref()
            .zip(key_event(key, flags))
            .is_some_and(|(context, key)| dispatch(&self.state, context, key));
        Ok(eaten.into())
    }

    fn OnTestKeyUp(&self, _: Ref<'_, ITfContext>, _: WPARAM, _: LPARAM) -> Result<BOOL> {
        Ok(false.into())
    }
    fn OnKeyUp(&self, _: Ref<'_, ITfContext>, _: WPARAM, _: LPARAM) -> Result<BOOL> {
        Ok(false.into())
    }
    fn OnPreservedKey(&self, _: Ref<'_, ITfContext>, _: *const windows_core::GUID) -> Result<BOOL> {
        Ok(false.into())
    }
}

fn key_event(key: WPARAM, flags: LPARAM) -> Option<KeyEvent> {
    if [VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
        .iter()
        .any(|modifier| unsafe { GetKeyState(modifier.0.into()) } < 0)
    {
        return None;
    }
    let virtual_key = VIRTUAL_KEY(key.0.try_into().ok()?);
    let shifted = unsafe { GetKeyState(VK_SHIFT.0.into()) } < 0;
    if matches!(
        virtual_key,
        VK_OEM_1
            | VK_OEM_2
            | VK_OEM_3
            | VK_OEM_4
            | VK_OEM_5
            | VK_OEM_6
            | VK_OEM_7
            | VK_OEM_8
            | VK_OEM_102
            | VK_OEM_COMMA
            | VK_OEM_PERIOD
            | VK_OEM_MINUS
            | VK_OEM_PLUS
    ) || (shifted && (VK_0.0..=VK_9.0).contains(&virtual_key.0))
    {
        return punctuation_key(virtual_key, flags);
    }
    if shifted {
        return matches!(virtual_key.0 as u8, b'A'..=b'F')
            .then_some(KeyEvent::Char(char::from(virtual_key.0 as u8)));
    }
    Some(match virtual_key {
        VIRTUAL_KEY(code) if (VK_A.0..=VK_Z.0).contains(&code) => {
            KeyEvent::Char(char::from(key.0 as u8 + (b'a' - b'A')))
        }
        VIRTUAL_KEY(code) if (VK_0.0..=VK_9.0).contains(&code) => {
            KeyEvent::Char(char::from(key.0 as u8))
        }
        VIRTUAL_KEY(code) if (VK_NUMPAD0.0..=VK_NUMPAD9.0).contains(&code) => {
            KeyEvent::Char(char::from(b'0' + (code - VK_NUMPAD0.0) as u8))
        }
        VK_SPACE => KeyEvent::Space,
        VK_RETURN => KeyEvent::Enter,
        VK_ESCAPE => KeyEvent::Escape,
        VK_BACK => KeyEvent::Backspace,
        VK_UP => KeyEvent::Up,
        VK_DOWN => KeyEvent::Down,
        VK_PRIOR => KeyEvent::PageUp,
        VK_NEXT => KeyEvent::PageDown,
        _ => return None,
    })
}

fn punctuation_key(key: VIRTUAL_KEY, flags: LPARAM) -> Option<KeyEvent> {
    let mut keyboard = [0; 256];
    unsafe { GetKeyboardState(&mut keyboard) }.ok()?;
    let scan_code = ((flags.0 >> 16) & 0xff) as u32;
    let mut utf16 = [0; 8];
    // This path also runs during OnTestKeyDown, so leave dead-key state untouched.
    let count = unsafe {
        ToUnicodeEx(
            key.0.into(),
            scan_code,
            &keyboard,
            &mut utf16,
            4,
            Some(GetKeyboardLayout(0)),
        )
    };
    let ch = char::from_u32(utf16[0].into())?;
    (count == 1 && ch.is_ascii_punctuation()).then_some(KeyEvent::Char(ch))
}

fn accepts_key(state: &StateRef, key: KeyEvent) -> bool {
    let state = state.borrow();
    if state.activation.is_none() || state.busy {
        return false;
    }
    let view = state.session.view();
    match key {
        KeyEvent::Char(ch) => state.session.accepts_char(ch),
        KeyEvent::Backspace | KeyEvent::Escape | KeyEvent::Space | KeyEvent::Enter => {
            !view.preedit.is_empty()
        }
        _ => view.page.is_some(),
    }
}

fn keyboard_disabled(context: &ITfContext) -> bool {
    unsafe {
        context
            .GetStatus()
            .map_or(true, |status| status.dwDynamicFlags & TF_SD_READONLY != 0)
            || context
                .cast::<ITfCompartmentMgr>()
                .and_then(|manager| manager.GetCompartment(&GUID_COMPARTMENT_KEYBOARD_DISABLED))
                .and_then(|compartment| compartment.GetValue())
                .ok()
                .and_then(|value| i32::try_from(&value).ok())
                .is_some_and(|value| value != 0)
    }
}

fn sensitive(context: &ITfContext, cookie: u32, range: &ITfRange) -> Result<bool> {
    let value = unsafe {
        context
            .GetAppProperty(&GUID_PROP_INPUTSCOPE)?
            .GetValue(cookie, range)?
    };
    let Ok(scope) = IUnknown::try_from(&value).and_then(|object| object.cast::<ITfInputScope>())
    else {
        return Ok(false);
    };
    let mut scopes = ptr::null_mut();
    let mut count = 0;
    unsafe {
        scope.GetInputScopes(&mut scopes, &mut count)?;
        let sensitive = !scopes.is_null()
            && std::slice::from_raw_parts(scopes, count as usize)
                .iter()
                .any(|scope| {
                    matches!(
                        *scope,
                        IS_PASSWORD
                            | IS_NUMERIC_PASSWORD
                            | IS_NUMERIC_PIN
                            | IS_ALPHANUMERIC_PIN
                            | IS_ALPHANUMERIC_PIN_SET
                    )
                });
        CoTaskMemFree(Some(scopes.cast()));
        Ok(sensitive)
    }
}

#[implement(ITfEditSession)]
struct EditSession(Box<dyn Fn(u32) -> Result<()>>);

impl ITfEditSession_Impl for EditSession_Impl {
    fn DoEditSession(&self, cookie: u32) -> Result<()> {
        (self.0)(cookie)
    }
}

fn dispatch(state: &StateRef, context: &ITfContext, key: KeyEvent) -> bool {
    if !accepts_key(state, key) {
        return false;
    }
    if keyboard_disabled(context) {
        cancel(state);
        return false;
    }
    let (client, same_context) = {
        let state = state.borrow();
        (
            state
                .activation
                .as_ref()
                .map(|activation| activation.client),
            state
                .active
                .as_ref()
                .is_none_or(|active| &active.context == context),
        )
    };
    let Some(client) = client else { return false };
    if !same_context {
        cancel(state);
    }

    let processed = Rc::new(Cell::new(false));
    let result = processed.clone();
    let state_ref = state.clone();
    let edit_context = context.clone();
    let edit: ITfEditSession = EditSession(Box::new(move |cookie| {
        let insert = edit_context.cast::<ITfInsertAtSelection>()?;
        let selection = unsafe { insert.InsertTextAtSelection(cookie, TF_IAS_QUERYONLY, &[])? };
        if sensitive(&edit_context, cookie, &selection).unwrap_or(false) {
            cancel(&state_ref);
            return Ok(());
        }
        let outcome = {
            let mut state = state_ref.borrow_mut();
            let State {
                session,
                settings,
                appearance,
                ..
            } = &mut *state;
            let first_letter =
                session.view().preedit.is_empty() && matches!(key, KeyEvent::Char('a'..='z'));
            let settings = if first_letter {
                let settings = settings.as_ref().and_then(|snapshot| snapshot.current());
                if let Some(settings) = &settings {
                    *appearance = settings.appearance.clone();
                    session.set_pinyin_layout(settings.input.pinyin_layout.into());
                }
                settings
            } else {
                None
            };
            session.process_key_with_page_size(key, || {
                settings.map(|settings| settings.input.candidate_count)
            })
        };
        if outcome == KeyOutcome::Unhandled {
            return Ok(());
        }
        result.set(true);
        let update = update_composition(&state_ref, &edit_context, cookie, &selection, outcome);
        if update.is_err() {
            cancel(&state_ref);
        }
        update
    }))
    .into();
    state.borrow_mut().busy = true;
    let _ = unsafe { context.RequestEditSession(client, &edit, TF_ES_SYNC | TF_ES_READWRITE) };
    state.borrow_mut().busy = false;
    processed.get()
}

#[implement(ITfCompositionSink)]
struct CompositionSink(Weak<RefCell<State>>);

impl ITfCompositionSink_Impl for CompositionSink_Impl {
    fn OnCompositionTerminated(&self, _: u32, composition: Ref<'_, ITfComposition>) -> Result<()> {
        if let Some(state) = self.0.upgrade() {
            let active = state
                .borrow()
                .active
                .as_ref()
                .is_some_and(|active| Some(&active.object) == composition.as_ref());
            if active {
                state.borrow_mut().active.take();
                cancel(&state);
            }
        }
        Ok(())
    }
}

fn update_composition(
    state: &StateRef,
    context: &ITfContext,
    cookie: u32,
    selection: &ITfRange,
    outcome: KeyOutcome,
) -> Result<()> {
    let (active, preedit, panel) = {
        let state = state.borrow();
        (
            state.active.clone(),
            state.session.view().preedit.to_owned(),
            state.panel.clone(),
        )
    };
    let commit = match outcome {
        KeyOutcome::Commit(text) => Some(text),
        _ => None,
    };
    if preedit.is_empty() {
        if let Some(panel) = panel {
            panel.hide();
        }
        if let Some(active) = active {
            let text = commit.as_deref().unwrap_or("");
            let range = unsafe { active.object.GetRange()? };
            write_text(context, cookie, &range, text)?;
            unsafe { active.object.EndComposition(cookie)? };
            state.borrow_mut().active = None;
        } else if let Some(text) = commit {
            let insert = context.cast::<ITfInsertAtSelection>()?;
            let utf16: Vec<_> = text.encode_utf16().collect();
            unsafe {
                insert.InsertTextAtSelection(cookie, INSERT_TEXT_AT_SELECTION_FLAGS(0), &utf16)?
            };
        }
        return Ok(());
    }

    let active = if let Some(active) = active {
        active
    } else {
        let composition = context.cast::<ITfContextComposition>()?;
        let sink: ITfCompositionSink = CompositionSink(Rc::downgrade(state)).into();
        let object = unsafe { composition.StartComposition(cookie, selection, &sink)? };
        let active = Composition {
            context: context.clone(),
            object,
        };
        state.borrow_mut().active = Some(active.clone());
        active
    };
    let range = unsafe { active.object.GetRange()? };
    write_text(context, cookie, &range, &preedit)?;
    if let Some(panel) = panel {
        let anchor = candidate_anchor(context, cookie, &range).ok();
        let state = state.borrow();
        if let Some((page, anchor)) = state.session.view().page.zip(anchor) {
            panel.show(page, anchor, &state.appearance);
        } else {
            panel.hide();
        }
    }
    Ok(())
}

fn write_text(context: &ITfContext, cookie: u32, range: &ITfRange, text: &str) -> Result<()> {
    let utf16: Vec<_> = text.encode_utf16().collect();
    unsafe {
        range.SetText(cookie, 0, &utf16)?;
        let end = range.Clone()?;
        end.Collapse(cookie, TF_ANCHOR_END)?;
        let mut selection = TF_SELECTION {
            range: ManuallyDrop::new(Some(end)),
            style: TF_SELECTIONSTYLE {
                ase: TF_AE_END,
                fInterimChar: false.into(),
            },
        };
        let result = context.SetSelection(cookie, std::slice::from_ref(&selection));
        ManuallyDrop::drop(&mut selection.range);
        result
    }
}

fn candidate_anchor(context: &ITfContext, cookie: u32, range: &ITfRange) -> Result<Anchor> {
    unsafe {
        let view = context.GetActiveView()?;
        let mut rect = RECT::default();
        let mut clipped = BOOL::default();
        let end = range.Clone()?;
        end.Collapse(cookie, TF_ANCHOR_END)?;
        view.GetTextExt(cookie, &end, &mut rect, &mut clipped)?;
        Ok(Anchor {
            rect,
            owner: view.GetWnd().unwrap_or_default(),
        })
    }
}

fn cancel(state: &StateRef) {
    let (active, client, panel) = {
        let mut state = state.borrow_mut();
        state.session.reset();
        (
            state.active.take(),
            state
                .activation
                .as_ref()
                .map(|activation| activation.client),
            state.panel.clone(),
        )
    };
    if let Some(panel) = panel {
        panel.hide();
    }
    if let Some((active, client)) = active.zip(client) {
        let context = active.context;
        let composition = active.object;
        let edit: ITfEditSession = EditSession(Box::new(move |cookie| unsafe {
            let text_result = composition
                .GetRange()
                .and_then(|range| range.SetText(cookie, 0, &[]));
            let end_result = composition.EndComposition(cookie);
            text_result.and(end_result)
        }))
        .into();
        let _ = unsafe { context.RequestEditSession(client, &edit, TF_ES_ASYNC | TF_ES_READWRITE) };
    }
}
