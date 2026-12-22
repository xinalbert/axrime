//! Candidate panel shared by egui front ends.

#![forbid(unsafe_code)]

use axrime_core::CandidatePage;
use egui::{Align2, Color32, Context, FontId, Pos2, Rect, Stroke, StrokeKind, pos2, vec2};
use fluent_bundle::FluentArgs;

mod fonts;
mod locale;
#[cfg(feature = "software")]
mod software;
pub use fonts::set_system_fonts;
pub use locale::Locale;
#[cfg(feature = "software")]
pub use software::SoftwarePanel;

pub const WIDTH: f32 = 252.0;
const INSET: f32 = 6.0;
const ROW_HEIGHT: f32 = 23.0;
const ROW_GAP: f32 = 2.0;
const FOOTER_HEIGHT: f32 = 28.0;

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

struct Palette {
    background: Color32,
    border: Color32,
    text: Color32,
    secondary: Color32,
    selected: Color32,
    accent: Color32,
    control: Color32,
    disabled: Color32,
}

impl Palette {
    fn new(dark: bool) -> Self {
        if dark {
            Self {
                background: Color32::from_rgb(28, 30, 35),
                border: Color32::from_rgb(52, 55, 63),
                text: Color32::from_rgb(239, 241, 247),
                secondary: Color32::from_rgb(163, 171, 187),
                selected: Color32::from_rgb(39, 53, 78),
                accent: Color32::from_rgb(167, 198, 255),
                control: Color32::from_rgb(41, 45, 54),
                disabled: Color32::from_rgb(105, 112, 128),
            }
        } else {
            Self {
                background: Color32::from_rgb(252, 252, 254),
                border: Color32::from_rgb(221, 225, 233),
                text: Color32::from_rgb(37, 42, 55),
                secondary: Color32::from_rgb(88, 99, 120),
                selected: Color32::from_rgb(230, 239, 255),
                accent: Color32::from_rgb(35, 78, 155),
                control: Color32::from_rgb(237, 240, 246),
                disabled: Color32::from_rgb(151, 159, 174),
            }
        }
    }
}

pub fn height(page: CandidatePage<'_>) -> f32 {
    let count = page.candidates.len();
    let footer = if page.is_paginated() {
        FOOTER_HEIGHT
    } else {
        0.0
    };
    2.0 * INSET + count as f32 * ROW_HEIGHT + count.saturating_sub(1) as f32 * ROW_GAP + footer
}

/// Draw a candidate page and return its clickable regions in screen points.
pub fn candidates(
    context: &Context,
    page: CandidatePage<'_>,
    locale: &Locale,
    dark: bool,
) -> Vec<(Rect, PanelAction)> {
    let mut regions = Vec::with_capacity(page.candidates.len() + 2);
    let colors = Palette::new(dark);
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(colors.background))
        .show(context, |ui| {
            let bounds = ui.max_rect();
            let painter = ui.painter();
            painter.rect_stroke(
                bounds,
                10,
                Stroke::new(1.0_f32, colors.border),
                StrokeKind::Inside,
            );
            let content = bounds.shrink(INSET);
            for (index, candidate) in page.candidates.iter().enumerate() {
                let top = content.top() + index as f32 * (ROW_HEIGHT + ROW_GAP);
                let row = Rect::from_min_size(
                    pos2(content.left(), top),
                    vec2(content.width(), ROW_HEIGHT),
                );
                let selected = index == page.selected_index;
                if selected {
                    painter.rect_filled(row, 6, colors.selected);
                }
                painter.text(
                    pos2(row.left() + 14.0, row.center().y),
                    Align2::CENTER_CENTER,
                    index + 1,
                    FontId::monospace(11.0),
                    if selected {
                        colors.accent
                    } else {
                        colors.secondary
                    },
                );
                let left = row.left() + 28.0;
                let mut label = egui::text::LayoutJob::simple_singleline(
                    candidate.text.as_ref().to_owned(),
                    FontId::proportional(15.0),
                    colors.text,
                );
                label.wrap.max_width = row.right() - left - 8.0;
                label.wrap.max_rows = 1;
                let galley = painter.layout_job(label);
                if galley.mesh_bounds.is_positive() {
                    let top = row.center().y - galley.mesh_bounds.center().y;
                    painter.galley(pos2(left, top), galley, colors.text);
                }
                regions.push((row, PanelAction::Select(index)));
            }
            if page.is_paginated() {
                let top = content.bottom() - FOOTER_HEIGHT;
                painter.hline(
                    content.x_range(),
                    top + 4.0,
                    Stroke::new(1.0_f32, colors.border),
                );
                let mut args = FluentArgs::new();
                args.set("number", page.number + 1);
                painter.text(
                    pos2(content.left() + 8.0, top + 18.0),
                    Align2::LEFT_CENTER,
                    locale.message("page-number", Some(&args)),
                    FontId::proportional(11.0),
                    colors.secondary,
                );
                for (offset, label, action, enabled) in [
                    (68.0, "‹ -", PanelAction::PreviousPage, page.number > 0),
                    (32.0, "= ›", PanelAction::NextPage, !page.is_last),
                ] {
                    let button = Rect::from_min_size(
                        pos2(content.right() - offset, top + 8.0),
                        vec2(32.0, 20.0),
                    );
                    let text_color = if enabled {
                        painter.rect_filled(button, 5, colors.control);
                        regions.push((button, action));
                        colors.text
                    } else {
                        colors.disabled
                    };
                    painter.text(
                        button.center(),
                        Align2::CENTER_CENTER,
                        label,
                        FontId::monospace(11.0),
                        text_color,
                    );
                }
            }
        });
    regions
}

pub fn action_at(regions: &[(Rect, PanelAction)], point: Pos2) -> Option<PanelAction> {
    regions
        .iter()
        .find_map(|(rect, action)| rect.contains(point).then_some(*action))
}
