use std::cell::RefCell;
use std::mem::size_of;
use std::rc::Rc;
use std::sync::OnceLock;

use axrime_config::Appearance;
use axrime_core::{CandidatePage, KeyEvent};
use axrime_egui::SoftwarePanel;
use windows::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Globalization::GetUserDefaultLocaleName;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_core::w;

pub(crate) struct Anchor {
    pub rect: RECT,
    pub owner: HWND,
}

struct Content {
    render: RefCell<SoftwarePanel>,
    select: Box<dyn Fn(KeyEvent)>,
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
        let content = Rc::new(Content {
            render: RefCell::new(SoftwarePanel::new(&[&language])),
            select: Box::new(select),
        });
        unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, Rc::as_ptr(&content) as isize) };
        Some(Self { window, content })
    }

    pub fn show(&self, page: CandidatePage<'_>, anchor: Anchor, appearance: Appearance) {
        let [width, height] = {
            let scale = unsafe { GetDpiForWindow(anchor.owner) }.max(96) as f32 / 96.0;
            let mut render = self.content.render.borrow_mut();
            render.draw(page, scale, appearance, false);
            render.frame().0.map(|size| size as i32)
        };
        let (x, y) = position(anchor.rect, width, height);
        unsafe {
            let _ = SetWindowPos(
                self.window,
                Some(HWND_TOPMOST),
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = InvalidateRect(Some(self.window), None, false);
        }
    }

    pub fn hide(&self) {
        unsafe {
            let _ = ShowWindow(self.window, SW_HIDE);
        }
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        unsafe {
            SetWindowLongPtrW(self.window, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.window);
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
            WM_PAINT => {
                paint(window, &content.render.borrow());
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                let x = lparam.0 as i16 as f32;
                let y = (lparam.0 >> 16) as i16 as f32;
                let key = content
                    .render
                    .borrow()
                    .click(x, y)
                    .and_then(|action| action.key());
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

fn paint(window: HWND, render: &SoftwarePanel) {
    let ([width, height], pixels) = render.frame();
    let mut paint = PAINTSTRUCT::default();
    unsafe {
        let dc = BeginPaint(window, &mut paint);
        if !pixels.is_empty() {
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
            StretchDIBits(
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
        }
        let _ = EndPaint(window, &paint);
    }
}
