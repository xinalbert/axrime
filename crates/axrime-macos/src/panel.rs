use std::slice;

use axrime_config::Appearance;
use axrime_core::{Candidate, CandidatePage};
use axrime_egui::{PanelAction, SoftwarePanel};
use egui::{Pos2, Rect};

use crate::{InputSession, Text, axrime_session_key};

struct PanelPage {
    number: usize,
    is_last: bool,
    selected_index: usize,
    candidates: Vec<Candidate>,
    appearance: Appearance,
}

struct PanelHits(Vec<(Rect, PanelAction)>);

impl PanelPage {
    fn view(&self) -> CandidatePage<'_> {
        CandidatePage {
            number: self.number,
            is_last: self.is_last,
            selected_index: self.selected_index,
            candidates: &self.candidates,
        }
    }
}

#[repr(C)]
struct PanelSize {
    width: f32,
    height: f32,
}

#[repr(C)]
struct PanelPixels {
    bytes: *const u8,
    width: u32,
    height: u32,
    hits: *mut PanelHits,
}

#[unsafe(no_mangle)]
extern "C" fn axrime_panel_page_new(session: &InputSession) -> *mut PanelPage {
    let Some(page) = session.session.view().page else {
        return std::ptr::null_mut();
    };
    Box::into_raw(Box::new(PanelPage {
        number: page.number,
        is_last: page.is_last,
        selected_index: page.selected_index,
        candidates: page.candidates.to_vec(),
        appearance: session.appearance,
    }))
}

#[unsafe(no_mangle)]
extern "C" fn axrime_panel_page_matches(page: &PanelPage, session: &InputSession) -> bool {
    session.session.view().page.is_some_and(|current| {
        page.number == current.number
            && page.is_last == current.is_last
            && page.selected_index == current.selected_index
            && page.candidates == current.candidates
            && page.appearance == session.appearance
    })
}

#[unsafe(no_mangle)]
extern "C" fn axrime_panel_page_size(page: &PanelPage) -> PanelSize {
    let size = axrime_egui::size(page.view(), page.appearance.layout);
    PanelSize {
        width: size.x,
        height: size.y,
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn axrime_panel_page_free(page: *mut PanelPage) {
    // SAFETY: The caller consumes the single handle returned by axrime_panel_page_new.
    drop(unsafe { Box::from_raw(page) });
}

#[unsafe(no_mangle)]
unsafe extern "C" fn axrime_panel_new(languages: Text) -> *mut SoftwarePanel {
    // SAFETY: Objective-C provides an NSData-backed UTF-8 span, valid for this call.
    let languages = unsafe { slice::from_raw_parts(languages.bytes, languages.len) };
    let languages = std::str::from_utf8(languages).unwrap_or_default();
    let languages: Vec<_> = languages.lines().collect();
    Box::into_raw(Box::new(SoftwarePanel::new(&languages)))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn axrime_panel_free(panel: *mut SoftwarePanel) {
    if !panel.is_null() {
        // SAFETY: The caller consumes the single handle returned by axrime_panel_new.
        drop(unsafe { Box::from_raw(panel) });
    }
}

#[unsafe(no_mangle)]
extern "C" fn axrime_panel_draw(
    panel: &mut SoftwarePanel,
    page: &PanelPage,
    scale: f32,
    dark: bool,
) -> PanelPixels {
    panel.draw_with_transparent_corners(page.view(), scale, page.appearance, dark);
    let ([width, height], pixels) = panel.frame();
    PanelPixels {
        bytes: pixels.as_ptr(),
        width,
        height,
        hits: Box::into_raw(Box::new(PanelHits(panel.hit_regions().to_vec()))),
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn axrime_panel_hits_free(hits: *mut PanelHits) {
    // SAFETY: The caller consumes the single hit-region handle returned by axrime_panel_draw.
    drop(unsafe { Box::from_raw(hits) });
}

#[unsafe(no_mangle)]
extern "C" fn axrime_panel_click(
    hits: &PanelHits,
    session: &mut InputSession,
    x: f32,
    y: f32,
) -> bool {
    let Some(action) = axrime_egui::action_at(&hits.0, Pos2::new(x, y)) else {
        return false;
    };
    let scalar = match action {
        PanelAction::Select(index) => '1' as u32 + index as u32,
        PanelAction::PreviousPage => 0xf72c,
        PanelAction::NextPage => 0xf72d,
    };
    axrime_session_key(session, scalar)
}
