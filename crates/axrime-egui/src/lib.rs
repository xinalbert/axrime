//! Candidate panel shared by egui front ends.

#![forbid(unsafe_code)]

use axrime_core::CandidatePage;
use egui::{Button, Context, Pos2, Rect, Vec2};
use fluent_bundle::FluentArgs;

mod fonts;
mod locale;
#[cfg(feature = "software")]
mod software;
pub use fonts::set_system_fonts;
pub use locale::Locale;
#[cfg(feature = "software")]
pub use software::SoftwarePanel;

pub const WIDTH: f32 = 280.0;
const INSET: f32 = 6.0;
const ROW_HEIGHT: f32 = 30.0;
const ROW_GAP: f32 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelAction {
    Select(usize),
    PreviousPage,
    NextPage,
}

impl PanelAction {
    pub fn key(self) -> Option<axrime_core::KeyEvent> {
        use axrime_core::KeyEvent;
        match self {
            Self::Select(index) => b"123456789"
                .get(index)
                .map(|&digit| KeyEvent::Char(digit.into())),
            Self::PreviousPage => Some(KeyEvent::PageUp),
            Self::NextPage => Some(KeyEvent::PageDown),
        }
    }
}

fn show_navigation(page: CandidatePage<'_>) -> bool {
    page.number > 0 || !page.is_last
}

pub fn height(page: CandidatePage<'_>) -> f32 {
    let count = page.candidates.len() + usize::from(show_navigation(page));
    2.0 * INSET + count as f32 * ROW_HEIGHT + count.saturating_sub(1) as f32 * ROW_GAP
}

/// Draw a candidate page and return its clickable regions in screen points.
pub fn candidates(
    context: &Context,
    page: CandidatePage<'_>,
    locale: &Locale,
    dark: bool,
) -> Vec<(Rect, PanelAction)> {
    let mut regions = Vec::with_capacity(page.candidates.len() + 2);
    let fill = if dark {
        egui::Color32::from_gray(34)
    } else {
        egui::Color32::from_gray(251)
    };
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(fill).inner_margin(INSET))
        .show(context, |ui| {
            ui.spacing_mut().item_spacing.y = ROW_GAP;
            for (index, candidate) in page.candidates.iter().enumerate() {
                let label = format!("{}.  {}", index + 1, candidate.text);
                let button = Button::selectable(index == page.selected_index, label)
                    .wrap_mode(egui::TextWrapMode::Truncate);
                let size = Vec2::new(ui.available_width(), ROW_HEIGHT);
                let response = ui.add_sized(size, button);
                regions.push((response.rect, PanelAction::Select(index)));
            }
            if show_navigation(page) {
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 2.0 * ui.spacing().item_spacing.x) / 3.0;
                    let size = Vec2::new(width, ROW_HEIGHT);
                    let previous = ui.add_enabled(
                        page.number > 0,
                        Button::new(locale.message("previous-page", None).as_ref()).min_size(size),
                    );
                    let mut args = FluentArgs::new();
                    args.set("number", page.number + 1);
                    ui.add_sized(
                        size,
                        egui::Label::new(locale.message("page-number", Some(&args)).as_ref()),
                    );
                    let next = ui.add_enabled(
                        !page.is_last,
                        Button::new(locale.message("next-page", None).as_ref()).min_size(size),
                    );
                    if previous.enabled() {
                        regions.push((previous.rect, PanelAction::PreviousPage));
                    }
                    if next.enabled() {
                        regions.push((next.rect, PanelAction::NextPage));
                    }
                });
            }
        });
    regions
}

pub fn action_at(regions: &[(Rect, PanelAction)], point: Pos2) -> Option<PanelAction> {
    regions
        .iter()
        .find_map(|(rect, action)| rect.contains(point).then_some(*action))
}
