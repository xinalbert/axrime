use std::cell::RefCell;
use std::mem::size_of;
use std::rc::Rc;
use std::sync::OnceLock;

use axrime_config::Appearance;
use axrime_core::{CandidatePage, KeyEvent};
use axrime_egui::{PanelFrame, PanelRenderer};
use windows::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Globalization::GetUserDefaultLocaleName;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_core::w;

const REFRESH: u32 = WM_APP + 1;

#[derive(Clone, Copy)]
pub(crate) struct Anchor {
    pub rect: RECT,
    pub owner: HWND,
}

struct Content {
    view: RefCell<View>,
    select: Box<dyn Fn(KeyEvent)>,
}

struct View {
    renderer: PanelRenderer,
    anchor: Option<Anchor>,
    frame: Option<PanelFrame>,
    painted: bool,
    pressed: bool,
    visible: bool,
    refresh_queued: bool,
}

pub(crate) struct Panel {
    window: HWND,
    content: Rc<Content>,
}

impl Panel {
    pub fn new(select: impl Fn(KeyEvent) + 'static) -> Option<Self> {
        let module = crate::registration::module().ok()?;
        let instance = HINSTANCE(module.0);
        static REGISTERED: OnceLock<bool> = OnceLock::new();
        if !*REGISTERED.get_or_init(|| unsafe {
            RegisterClassW(&WNDCLASSW {
                hInstance: instance,
                lpszClassName: w!("AxRimeCandidateWindow"),
                lpfnWndProc: Some(window_proc),
                ..Default::default()
            }) != 0
                || GetLastError() == ERROR_CLASS_ALREADY_EXISTS
        }) {
            return None;
        }
        let window = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                w!("AxRimeCandidateWindow"),
                w!("AxRime"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance),
                None,
            )
        }
        .ok()?;
        let mut language = [0; 85];
        let len = unsafe { GetUserDefaultLocaleName(&mut language) };
        let language = String::from_utf16_lossy(&language[..len.saturating_sub(1) as usize]);
        // The worker only posts a message. The window and its state belong to
        // the apartment that created them.
        let handle = window.0 as usize;
        let renderer = match PanelRenderer::new(language, move || {
            let _ = unsafe { PostMessageW(Some(HWND(handle as _)), REFRESH, WPARAM(0), LPARAM(0)) };
        }) {
            Ok(renderer) => renderer,
            Err(_) => {
                let _ = unsafe { DestroyWindow(window) };
                return None;
            }
        };
        let content = Rc::new(Content {
            view: RefCell::new(View {
                renderer,
                anchor: None,
                frame: None,
                painted: false,
                pressed: false,
                visible: false,
                refresh_queued: false,
            }),
            select: Box::new(select),
        });
        unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, Rc::as_ptr(&content) as isize) };
        Some(Self { window, content })
    }

    pub fn show(&self, page: CandidatePage<'_>, anchor: Anchor, appearance: &Appearance) {
        let scale = unsafe { GetDpiForWindow(anchor.owner) }.max(96) as f32 / 96.0;
        let mut view = self.content.view.borrow_mut();
        let moved = view.anchor.is_none_or(|old| old.rect != anchor.rect);
        view.anchor = Some(anchor);
        if view.renderer.submit(page, scale, appearance) {
            view.invalidate();
            if view.visible {
                view.queue_refresh(self.window);
            }
        } else if moved && view.visible {
            view.queue_refresh(self.window);
        }
    }

    pub fn hide(&self) {
        let mut view = self.content.view.borrow_mut();
        view.renderer.clear();
        view.anchor = None;
        view.invalidate();
        if view.visible {
            view.queue_refresh(self.window);
        }
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        // Stop notifications before destroying the HWND. DllCanUnloadNow keeps
        // this module loaded while any active draw finishes.
        self.content
            .view
            .borrow_mut()
            .renderer
            .stop_without_waiting();
        unsafe {
            SetWindowLongPtrW(self.window, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.window);
        }
    }
}

impl View {
    fn invalidate(&mut self) {
        self.frame = None;
        self.painted = false;
        self.pressed = false;
    }

    fn queue_refresh(&mut self, window: HWND) {
        if !self.refresh_queued {
            self.refresh_queued =
                unsafe { PostMessageW(Some(window), REFRESH, WPARAM(0), LPARAM(0)) }.is_ok();
        }
    }
}

fn refresh(window: HWND, content: &Content) {
    let (target, redraw, was_visible) = {
        let mut view = content.view.borrow_mut();
        view.refresh_queued = false;
        let ready = view.renderer.take_frame();
        let redraw = ready.is_some();
        if let Some(frame) = ready {
            view.frame = Some(frame);
        }
        let target = view
            .anchor
            .zip(view.frame.as_ref())
            .map(|(anchor, frame)| (anchor.rect, frame.pixels().0.map(|size| size as i32)));
        let was_visible = view.visible;
        view.visible = target.is_some();
        (target, redraw, was_visible)
    };
    unsafe {
        if let Some((rect, [width, height])) = target {
            let (x, y) = position(rect, width, height);
            let _ = SetWindowPos(
                window,
                Some(HWND_TOPMOST),
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            if redraw {
                let _ = InvalidateRect(Some(window), None, false);
            }
        } else if was_visible {
            let _ = ShowWindow(window, SW_HIDE);
        }
    }
}

fn position(rect: RECT, width: i32, height: i32) -> (i32, i32) {
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let found = unsafe {
        GetMonitorInfoW(
            MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST),
            &mut monitor,
        )
    };
    if !found.as_bool() {
        return (rect.left, rect.bottom);
    }
    let area = monitor.rcWork;
    let x = rect
        .left
        .clamp(area.left, (area.right - width).max(area.left));
    let y = if rect.bottom + height <= area.bottom {
        rect.bottom
    } else {
        rect.top - height
    };
    (x, y.clamp(area.top, (area.bottom - height).max(area.top)))
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    let pointer = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *const Content;
    if !pointer.is_null() {
        // The window belongs to this apartment. Retain its content across a callback
        // that can deactivate the text service and destroy the window.
        let content = unsafe {
            Rc::increment_strong_count(pointer);
            Rc::from_raw(pointer)
        };
        match message {
            REFRESH => {
                refresh(window, &content);
                return LRESULT(0);
            }
            WM_PAINT => {
                let mut view = content.view.borrow_mut();
                view.painted = paint(window, view.frame.as_ref());
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                let mut view = content.view.borrow_mut();
                view.pressed = view.painted;
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                let x = lparam.0 as i16 as f32;
                let y = (lparam.0 >> 16) as i16 as f32;
                let key = {
                    let mut view = content.view.borrow_mut();
                    let pressed = std::mem::take(&mut view.pressed);
                    view.frame
                        .as_ref()
                        .filter(|_| pressed && view.painted)
                        .and_then(|frame| frame.click(x, y))
                        .and_then(|action| action.key())
                };
                if let Some(key) = key {
                    (content.select)(key);
                }
                return LRESULT(0);
            }
            _ => {}
        }
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

fn paint(window: HWND, frame: Option<&PanelFrame>) -> bool {
    let mut paint = PAINTSTRUCT::default();
    let mut painted = false;
    unsafe {
        let dc = BeginPaint(window, &mut paint);
        if let Some(frame) = frame {
            let ([width, height], pixels) = frame.pixels();
            let bitmap = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width as i32,
                    biHeight: -(height as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let lines = StretchDIBits(
                dc,
                0,
                0,
                width as i32,
                height as i32,
                0,
                0,
                width as i32,
                height as i32,
                Some(pixels.as_ptr().cast()),
                &bitmap,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            painted = lines != 0 && lines != GDI_ERROR;
        }
        let _ = EndPaint(window, &paint);
    }
    painted
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::time::{Duration, Instant};

    use axrime_core::{Engine, KeyOutcome, TableDictionary};

    use super::*;

    fn pump_until(condition: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut message = MSG::default();
        while !condition() {
            assert!(Instant::now() < deadline, "candidate window did not update");
            unsafe {
                if PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                } else {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        }
    }

    #[test]
    fn pending_page_invalidates_a_click_started_on_the_old_page() {
        let dictionary = TableDictionary::parse(include_str!(
            "../../axrime-core/tests/fixtures/mini_table.dict.yaml"
        ))
        .unwrap();
        let mut session = Engine::new(dictionary, 2).unwrap().new_session();
        let selected = Rc::new(Cell::new(None));
        let result = selected.clone();
        let panel = Panel::new(move |key| result.set(Some(key))).unwrap();
        let anchor = Anchor {
            owner: HWND::default(),
            rect: RECT {
                left: 20,
                top: 20,
                right: 22,
                bottom: 40,
            },
        };
        let appearance = Appearance::default();
        let mouse = LPARAM(40 | (20 << 16));

        session.process_key(KeyEvent::Char('a'));
        panel.show(session.view().page.unwrap(), anchor, &appearance);
        assert!(!unsafe { IsWindowVisible(panel.window) }.as_bool());
        pump_until(|| panel.content.view.borrow().painted);
        unsafe { SendMessageW(panel.window, WM_LBUTTONDOWN, None, Some(mouse)) };

        for key in [KeyEvent::PageDown, KeyEvent::PageUp, KeyEvent::PageDown] {
            session.process_key(key);
            panel.show(session.view().page.unwrap(), anchor, &appearance);
        }
        pump_until(|| panel.content.view.borrow().painted);
        unsafe { SendMessageW(panel.window, WM_LBUTTONUP, None, Some(mouse)) };
        assert!(selected.get().is_none());

        unsafe {
            SendMessageW(panel.window, WM_LBUTTONDOWN, None, Some(mouse));
            SendMessageW(panel.window, WM_LBUTTONUP, None, Some(mouse));
        }
        assert_eq!(
            session.process_key(selected.get().unwrap()),
            KeyOutcome::Commit("丙".into())
        );
        session.process_key(KeyEvent::Char('a'));
        panel.show(session.view().page.unwrap(), anchor, &appearance);
        panel.hide();
        pump_until(|| !unsafe { IsWindowVisible(panel.window) }.as_bool());
        assert!(!panel.content.view.borrow().painted);
    }
}
