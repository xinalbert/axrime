//! Candidate panel shared by egui front ends.

#![forbid(unsafe_code)]

use std::sync::Arc;

use axrime_config::{Appearance, CandidateLayout, HexColor, NumberAlignment};
use axrime_core::CandidatePage;
use egui::{
    Align2, Color32, Context, FontId, LayerId, Painter, Pos2, Rect, Rgba, Stroke, StrokeKind,
    TextureId, Vec2, emath::Rangef, pos2, text::Galley, vec2,
};
use fluent_bundle::FluentArgs;

mod emoji;
mod fonts;
mod locale;
#[cfg(feature = "software")]
mod renderer;
#[cfg(feature = "software")]
mod software;
pub use fonts::set_system_fonts;
pub use locale::Locale;
#[cfg(feature = "software")]
pub use renderer::PanelRenderer;
#[cfg(feature = "software")]
pub use software::{PanelFrame, SoftwarePanel};

pub const WIDTH: f32 = 252.0;
const INSET: f32 = 6.0;
const PANEL_RADIUS: u8 = 10;
const ROW_HEIGHT: f32 = 23.0;
const ROW_GAP: f32 = 2.0;
const FOOTER_HEIGHT: f32 = 28.0;
const MAX_WIDTH: f32 = 688.0;
const LABEL_LEFT: f32 = 28.0;
const LABEL_RIGHT: f32 = 8.0;
const EMOJI_SIZE: Vec2 = vec2(19.0, 19.0);

enum CellContent {
    Text(Arc<Galley>),
    Emoji(TextureId),
}

impl CellContent {
    fn size(&self) -> Vec2 {
        match self {
            Self::Text(galley) => vec2(
                galley.rect.width(),
                galley.rect.height().max(galley.mesh_bounds.height()),
            ),
            Self::Emoji(_) => EMOJI_SIZE,
        }
    }

    /// Paint the candidate and return the vertical bounds of its first visible line.
    fn paint(self, painter: &Painter, anchor: Pos2, text_color: Color32) -> Rangef {
        match self {
            Self::Text(galley) if galley.mesh_bounds.is_positive() => {
                let top = anchor.y - galley.mesh_bounds.center().y;
                let first_line = galley
                    .rows
                    .iter()
                    .find(|line| line.visuals.mesh_bounds.is_positive());
                let bounds = first_line.map_or(Rangef::point(anchor.y), |line| {
                    line.visuals
                        .mesh_bounds
                        .translate(vec2(0.0, top + line.pos.y))
                        .y_range()
                });
                painter.galley(pos2(anchor.x, top), galley, text_color);
                bounds
            }
            Self::Emoji(texture) => {
                let rect = Rect::from_min_size(anchor - vec2(0.0, EMOJI_SIZE.y / 2.0), EMOJI_SIZE);
                painter.image(
                    texture,
                    rect,
                    Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
                rect.y_range()
            }
            Self::Text(_) => Rangef::point(anchor.y),
        }
    }
}

struct PanelStyle {
    transparent_corners: bool,
    show_pager: bool,
    max_width: f32,
}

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
            Self::Select(index) => (index < 9).then_some(KeyEvent::SelectCandidate(index)),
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
    selected_text: Color32,
    accent: Color32,
    control: Color32,
    disabled: Color32,
}

impl Palette {
    fn new(appearance: Appearance, system_dark: bool) -> Self {
        let mut colors = if appearance.theme.is_dark(system_dark) {
            Self {
                background: Color32::from_rgb(28, 30, 35),
                border: Color32::from_rgb(52, 55, 63),
                text: Color32::from_rgb(239, 241, 247),
                secondary: Color32::from_rgb(163, 171, 187),
                selected: Color32::from_rgb(39, 53, 78),
                selected_text: Color32::from_rgb(239, 241, 247),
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
                selected_text: Color32::from_rgb(37, 42, 55),
                accent: Color32::from_rgb(35, 78, 155),
                control: Color32::from_rgb(237, 240, 246),
                disabled: Color32::from_rgb(151, 159, 174),
            }
        };
        if let Some(background) = appearance.background.map(color32) {
            let foreground = contrasting_text(background);
            colors.background = background;
            colors.text = foreground;
            colors.secondary = background.lerp_to_gamma(foreground, 0.78);
            colors.border = background.lerp_to_gamma(foreground, 0.22);
            colors.control = background.lerp_to_gamma(foreground, 0.12);
            colors.disabled = background.lerp_to_gamma(foreground, 0.46);
        }
        if let Some(highlight) = appearance.highlight.map(color32) {
            colors.selected = highlight;
            colors.selected_text = contrasting_text(highlight);
            colors.accent = colors.selected_text;
        }
        colors
    }
}

fn color32(color: HexColor) -> Color32 {
    let [r, g, b] = color.rgb();
    Color32::from_rgb(r, g, b)
}

fn contrasting_text(color: Color32) -> Color32 {
    let color = Rgba::from(color);
    let luminance = 0.2126 * color.r() + 0.7152 * color.g() + 0.0722 * color.b();
    if luminance < 0.179 {
        Color32::WHITE
    } else {
        Color32::BLACK
    }
}

fn layout_cells(
    painter: &Painter,
    page: CandidatePage<'_>,
    layout: CandidateLayout,
    max_width: f32,
    show_pager: bool,
    label_left: f32,
) -> (Vec2, Vec<(Rect, CellContent)>) {
    let content_width = max_width - 2.0 * INSET;
    let label_width = content_width - label_left - LABEL_RIGHT;
    let mut rows = Vec::with_capacity(page.candidates.len());
    let mut left = INSET;
    let mut top = INSET;
    let mut line_height: f32 = 0.0;
    let mut right = INSET;

    for candidate in page.candidates {
        let content = match emoji::texture(painter.ctx(), &candidate.text) {
            Some(texture) => CellContent::Emoji(texture),
            None => CellContent::Text(painter.layout(
                candidate.text.to_string(),
                FontId::proportional(15.0),
                Color32::PLACEHOLDER,
                label_width,
            )),
        };
        let size = content.size().ceil();
        let width = (label_left + size.x + LABEL_RIGHT).clamp(51.0, content_width);
        let height = ROW_HEIGHT.max(size.y + 4.0);
        if left > INSET && left + width > INSET + content_width {
            left = INSET;
            top += line_height + ROW_GAP;
            line_height = 0.0;
        }
        rows.push((
            Rect::from_min_size(pos2(left, top), vec2(width, height)),
            content,
        ));
        right = right.max(left + width);
        if layout == CandidateLayout::Vertical {
            top += height + ROW_GAP;
        } else {
            left += width + ROW_GAP;
            line_height = line_height.max(height);
        }
    }

    let minimum = if layout == CandidateLayout::Vertical {
        WIDTH
    } else if show_pager {
        152.0
    } else {
        0.0
    };
    let width = (right + INSET).max(minimum.min(max_width));
    let bottom = rows
        .iter()
        .map(|(row, _)| row.bottom())
        .fold(INSET, f32::max);
    let footer = if show_pager { FOOTER_HEIGHT } else { 0.0 };
    if layout == CandidateLayout::Vertical {
        for (row, _) in &mut rows {
            row.max.x = width - INSET;
        }
    }
    (vec2(width, bottom + INSET + footer), rows)
}

/// Draw a candidate page and return its size and clickable regions in screen points.
fn candidates_with_style(
    context: &Context,
    page: CandidatePage<'_>,
    locale: &Locale,
    appearance: Appearance,
    system_dark: bool,
    style: &PanelStyle,
) -> (Vec2, Vec<(Rect, PanelAction)>) {
    let mut regions = Vec::with_capacity(page.candidates.len() + 2);
    let colors = Palette::new(appearance, system_dark);
    let painter = context.layer_painter(LayerId::background());
    let show_pager = style.show_pager && page.is_paginated();
    let number_keys = page.uses_number_keys();
    let label_left = if number_keys { LABEL_LEFT } else { LABEL_RIGHT };
    let (size, rows) = layout_cells(
        &painter,
        page,
        appearance.layout,
        style.max_width,
        show_pager,
        label_left,
    );
    let bounds = Rect::from_min_size(Pos2::ZERO, size);
    let content = bounds.shrink(INSET);
    let painter = painter.with_clip_rect(bounds);
    painter.rect_filled(
        bounds,
        if style.transparent_corners {
            PANEL_RADIUS
        } else {
            0
        },
        colors.background,
    );
    painter.rect_stroke(
        bounds,
        PANEL_RADIUS,
        Stroke::new(1.0_f32, colors.border),
        StrokeKind::Inside,
    );
    for (index, (row, content)) in rows.into_iter().enumerate() {
        let selected = index == page.selected_index;
        if selected {
            painter.rect_filled(row, 6, colors.selected);
            if appearance.highlight.is_some() {
                painter.rect_stroke(
                    row,
                    6,
                    Stroke::new(
                        1.0_f32,
                        colors.selected.lerp_to_gamma(colors.selected_text, 0.30),
                    ),
                    StrokeKind::Inside,
                );
            }
        }
        let text_color = if selected {
            colors.selected_text
        } else {
            colors.text
        };
        let line = content.paint(
            &painter,
            pos2(row.left() + label_left, row.center().y),
            text_color,
        );
        if number_keys {
            let number = painter.layout_no_wrap(
                (index + 1).to_string(),
                FontId::monospace(11.0),
                Color32::PLACEHOLDER,
            );
            let bounds = number.mesh_bounds.y_range();
            let number_y = match appearance.number_alignment {
                NumberAlignment::Top => line.min - bounds.min,
                NumberAlignment::Center => line.center() - bounds.center(),
                NumberAlignment::Bottom => line.max - bounds.max,
            };
            let origin = pos2(
                row.left() + label_left / 2.0 - number.rect.center().x,
                number_y,
            );
            let color = if selected {
                colors.accent
            } else {
                colors.secondary
            };
            painter.galley(origin, number, color);
        }
        regions.push((row, PanelAction::Select(index)));
    }
    if show_pager {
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
            let button =
                Rect::from_min_size(pos2(content.right() - offset, top + 8.0), vec2(32.0, 20.0));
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
    (size, regions)
}

/// Draw a candidate page and return its clickable regions in screen points.
pub fn candidates(
    context: &Context,
    page: CandidatePage<'_>,
    locale: &Locale,
    appearance: Appearance,
    system_dark: bool,
    transparent_corners: bool,
) -> Vec<(Rect, PanelAction)> {
    let style = PanelStyle {
        transparent_corners,
        show_pager: true,
        max_width: context.content_rect().width().clamp(152.0, MAX_WIDTH),
    };
    candidates_with_style(context, page, locale, appearance, system_dark, &style).1
}

pub fn action_at(regions: &[(Rect, PanelAction)], point: Pos2) -> Option<PanelAction> {
    regions
        .iter()
        .find_map(|(rect, action)| rect.contains(point).then_some(*action))
}
