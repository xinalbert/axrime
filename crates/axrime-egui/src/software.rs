use axrime_config::Appearance;
use axrime_core::CandidatePage;
use egui::{Context, Pos2, RawInput, Rect, ViewportId, vec2};
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};

use crate::fonts::{HanVariant, set_candidate_fonts};
use crate::{Locale, PanelAction, PanelStyle};

pub struct SoftwarePanel {
    context: Context,
    locale: Locale,
    preferred_han: HanVariant,
    han_variant: HanVariant,
    font_family: Option<String>,
    renderer: EguiSoftwareRender,
    pixels: Vec<[u8; 4]>,
    regions: Vec<(Rect, PanelAction)>,
    scale: f32,
    size: [u32; 2],
}

impl SoftwarePanel {
    pub fn new(languages: &[&str]) -> Self {
        let context = Context::default();
        let han_variant = HanVariant::preferred(languages.iter().copied());
        set_candidate_fonts(&context, han_variant, None);
        Self {
            context,
            locale: Locale::new(languages.iter().copied()),
            preferred_han: han_variant,
            han_variant,
            font_family: None,
            renderer: EguiSoftwareRender::new(ColorFieldOrder::Bgra),
            pixels: Vec::new(),
            regions: Vec::new(),
            scale: 1.0,
            size: [0; 2],
        }
    }

    /// Use Japanese glyphs for a Japanese candidate page, restoring the preferred Chinese
    /// glyphs when switching back to Pinyin.
    pub fn set_japanese_candidates(&mut self, japanese: bool) {
        let variant = if japanese {
            HanVariant::Japanese
        } else {
            self.preferred_han
        };
        if variant != self.han_variant {
            self.han_variant = variant;
            set_candidate_fonts(&self.context, variant, self.font_family.as_deref());
        }
    }

    /// Set a platform emoji renderer before the panel's first draw.
    pub fn set_emoji_rasterizer(
        &mut self,
        rasterize: impl Fn(&str) -> Option<egui::ColorImage> + Send + Sync + 'static,
    ) {
        crate::emoji::set_rasterizer(&self.context, rasterize);
    }

    /// Render into a tightly packed, top-down BGRA buffer.
    pub fn draw(
        &mut self,
        page: CandidatePage<'_>,
        scale: f32,
        appearance: &Appearance,
        system_dark: bool,
    ) {
        self.draw_page(
            page,
            scale,
            appearance,
            system_dark,
            PanelStyle {
                transparent_corners: false,
                show_pager: true,
                max_width: crate::MAX_WIDTH,
            },
        );
    }

    pub fn draw_compact(
        &mut self,
        page: CandidatePage<'_>,
        scale: f32,
        appearance: &Appearance,
        system_dark: bool,
        max_width: f32,
    ) {
        self.draw_page(
            page,
            scale,
            appearance,
            system_dark,
            PanelStyle {
                transparent_corners: true,
                show_pager: false,
                max_width,
            },
        );
    }

    fn draw_page(
        &mut self,
        page: CandidatePage<'_>,
        scale: f32,
        appearance: &Appearance,
        system_dark: bool,
        mut style: PanelStyle,
    ) {
        let font_family = appearance
            .font_family
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty());
        if font_family != self.font_family.as_deref() {
            set_candidate_fonts(&self.context, self.han_variant, font_family);
            self.font_family = font_family.map(str::to_owned);
        }
        self.scale = scale.clamp(1.0, 4.0);
        style.max_width = style.max_width.clamp(152.0, crate::MAX_WIDTH).floor();
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                vec2(style.max_width, f32::INFINITY),
            )),
            ..Default::default()
        };
        input
            .viewports
            .entry(ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(self.scale);
        self.context
            .set_visuals(if appearance.theme.is_dark(system_dark) {
                egui::Visuals::dark()
            } else {
                egui::Visuals::light()
            });
        let mut points = egui::Vec2::ZERO;
        let output = self.context.run(input, |context| {
            (points, self.regions) = crate::candidates_with_style(
                context,
                page,
                &self.locale,
                appearance,
                system_dark,
                &style,
            );
        });
        let pixels = (points * self.scale).ceil();
        let [width, height] = [pixels.x as u32, pixels.y as u32];
        self.size = [width, height];
        self.pixels.resize(width as usize * height as usize, [0; 4]);
        self.pixels.fill([0; 4]);
        let primitives = self
            .context
            .tessellate(output.shapes, output.pixels_per_point);
        self.renderer.render(
            &mut BufferMutRef::new(&mut self.pixels, width as usize, height as usize),
            &primitives,
            &output.textures_delta,
            output.pixels_per_point,
        );
    }

    pub fn frame(&self) -> ([u32; 2], &[u8]) {
        (self.size, self.pixels.as_flattened())
    }

    pub fn click(&self, x: f32, y: f32) -> Option<PanelAction> {
        crate::action_at(&self.regions, Pos2::new(x, y) / self.scale)
    }

    /// Hit regions in logical points, paired with the last rendered frame.
    pub fn hit_regions(&self) -> &[(Rect, PanelAction)] {
        &self.regions
    }

    pub(crate) fn take_frame(&mut self) -> PanelFrame {
        PanelFrame {
            size: self.size,
            pixels: std::mem::take(&mut self.pixels),
            regions: std::mem::take(&mut self.regions),
            scale: self.scale,
        }
    }
}

/// Pixels and hit regions from the same completed draw, owned by the presenter.
pub struct PanelFrame {
    size: [u32; 2],
    pixels: Vec<[u8; 4]>,
    regions: Vec<(Rect, PanelAction)>,
    scale: f32,
}

impl PanelFrame {
    pub fn pixels(&self) -> ([u32; 2], &[u8]) {
        (self.size, self.pixels.as_flattened())
    }

    pub fn click(&self, x: f32, y: f32) -> Option<PanelAction> {
        crate::action_at(&self.regions, Pos2::new(x, y) / self.scale)
    }
}

#[cfg(test)]
mod tests {
    use axrime_config::{CandidateLayout, NumberAlignment, Theme};
    use axrime_core::{Engine, KeyEvent, KeyOutcome, PinyinDictionary, TableDictionary};
    use egui::emath::Rangef;

    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn a_custom_font_can_be_changed_and_missing_fonts_fall_back() {
        let dictionary =
            TableDictionary::parse("name: fonts\nversion: 1\n...\nPython 时间\ta\n").unwrap();
        let mut session = Engine::new(dictionary, 5).unwrap().new_session();
        session.process_key(KeyEvent::Char('a'));
        let page = session.view().page.unwrap();
        let mut panel = SoftwarePanel::new(&["zh-CN"]);
        let mut appearance = Appearance::default();
        panel.draw(page, 2.0, &appearance, false);
        let baseline = panel.frame().1.to_vec();

        appearance.font_family = Some("Menlo".into());
        panel.draw(page, 2.0, &appearance, false);
        assert_ne!(panel.frame().1, baseline);
        let font = egui::FontId::proportional(15.0);
        assert!(
            panel
                .context
                .fonts_mut(|fonts| fonts.has_glyphs(&font, "Python时间"))
        );

        appearance.font_family = Some("No such AxRime test font".into());
        panel.draw(page, 2.0, &appearance, false);
        assert_eq!(panel.frame().1, baseline);
        let key = panel.click(80.0, 30.0).and_then(PanelAction::key).unwrap();
        assert_eq!(
            session.process_key(key),
            KeyOutcome::Commit("Python 时间".into())
        );
    }

    #[test]
    fn a_scaled_click_selects_the_rendered_candidate() {
        let dictionary = TableDictionary::parse(include_str!(
            "../../axrime-core/tests/fixtures/mini_table.dict.yaml"
        ))
        .unwrap();
        let mut session = Engine::new(dictionary, 2).unwrap().new_session();
        session.process_key(KeyEvent::Char('a'));
        let mut panel = SoftwarePanel::new(&["zh-CN"]);
        panel.draw(
            session.view().page.unwrap(),
            2.0,
            &Appearance::default(),
            false,
        );

        let ([width, height], bytes) = panel.frame();
        assert_eq!(width, 2 * crate::WIDTH as u32);
        assert_eq!(bytes.len(), (width * height * 4) as usize);
        assert!(bytes.as_chunks::<4>().0.iter().any(|pixel| pixel[3] == 255));
        let second_row = panel.click(80.0, 100.0).and_then(PanelAction::key).unwrap();
        assert_eq!(
            session.process_key(second_row),
            KeyOutcome::Commit("乙".into())
        );
    }

    #[test]
    fn keyword_emoji_are_drawn_in_color_and_can_be_clicked() {
        let mut session = Engine::new_pinyin(PinyinDictionary::bundled().unwrap(), 5)
            .unwrap()
            .new_session();
        for letter in "daxiao".chars() {
            session.process_key(KeyEvent::Char(letter));
        }
        let mut panel = SoftwarePanel::new(&["zh-CN"]);
        let appearance = Appearance {
            theme: Theme::Dark,
            layout: CandidateLayout::Horizontal,
            ..Appearance::default()
        };
        let page = session.view().page.unwrap();
        for _ in 0..2 {
            panel.draw_compact(page, 2.0, &appearance, true, crate::MAX_WIDTH);
            let ([width, _], bytes) = panel.frame();
            for &index in &[2, 3] {
                let (rect, action) = panel.hit_regions()[index];
                assert_eq!(action, PanelAction::Select(index));
                let left = (rect.left() * 2.0) as usize;
                let right = (rect.right() * 2.0) as usize;
                let top = (rect.top() * 2.0) as usize;
                let bottom = (rect.bottom() * 2.0) as usize;
                assert!((top..bottom).any(|row| {
                    let offset = row * width as usize;
                    bytes[(offset + left) * 4..(offset + right) * 4]
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|[blue, green, red, alpha]| {
                            *red > 180 && *green > 110 && *blue < 120 && *alpha == 255
                        })
                }));
            }
        }
        let center = panel.hit_regions()[2].0.center() * 2.0;
        let key = panel
            .click(center.x, center.y)
            .and_then(PanelAction::key)
            .unwrap();
        assert_eq!(session.process_key(key), KeyOutcome::Commit("🤣".into()));
    }

    #[test]
    fn pager_clicks_follow_the_visible_page_boundaries() {
        let dictionary = TableDictionary::parse(include_str!(
            "../../axrime-core/tests/fixtures/mini_table.dict.yaml"
        ))
        .unwrap();
        let mut session = Engine::new(dictionary, 2).unwrap().new_session();
        session.process_key(KeyEvent::Char('a'));
        let mut panel = SoftwarePanel::new(&["en"]);
        let previous = crate::WIDTH - 58.0;
        let next = crate::WIDTH - 22.0;

        panel.draw(
            session.view().page.unwrap(),
            1.0,
            &Appearance::default(),
            true,
        );
        let ([_, height], _) = panel.frame();
        let footer = height as f32 - 16.0;
        assert_eq!(panel.click(previous, footer), None);
        let action = panel.click(next, footer).unwrap();
        assert_eq!(action, PanelAction::NextPage);
        session.process_key(action.key().unwrap());

        panel.draw(
            session.view().page.unwrap(),
            1.0,
            &Appearance::default(),
            false,
        );
        let ([_, height], _) = panel.frame();
        let footer = height as f32 - 16.0;
        assert_eq!(
            panel.click(previous, footer),
            Some(PanelAction::PreviousPage)
        );
        assert_eq!(panel.click(next, footer), None);
        assert_eq!(
            session.view().page.unwrap().candidates[0].text.as_ref(),
            "丙"
        );
    }

    #[test]
    fn compact_pages_leave_room_only_for_candidates() {
        let dictionary = TableDictionary::parse(include_str!(
            "../../axrime-core/tests/fixtures/mini_table.dict.yaml"
        ))
        .unwrap();
        let mut session = Engine::new(dictionary, 2).unwrap().new_session();
        session.process_key(KeyEvent::Char('a'));
        let mut panel = SoftwarePanel::new(&["zh-CN"]);
        for key in [KeyEvent::PageDown, KeyEvent::PageUp] {
            let page = session.view().page.unwrap();
            assert!(page.is_paginated());
            panel.draw_compact(page, 2.0, &Appearance::default(), true, 600.0);
            let regions = panel.hit_regions();
            assert_eq!(regions.len(), page.candidates.len());
            let (last, action) = regions.last().unwrap();
            assert_eq!(*action, PanelAction::Select(page.candidates.len() - 1));
            assert_eq!(
                panel.frame().0[1],
                ((last.bottom() + crate::INSET) * 2.0) as u32
            );
            session.process_key(key);
        }
    }

    #[test]
    fn custom_colors_and_horizontal_clicks_use_the_rendered_layout() {
        let dictionary = TableDictionary::parse(include_str!(
            "../../axrime-core/tests/fixtures/mini_table.dict.yaml"
        ))
        .unwrap();
        let mut session = Engine::new(dictionary, 2).unwrap().new_session();
        session.process_key(KeyEvent::Char('a'));
        let page = session.view().page.unwrap();
        let mut panel = SoftwarePanel::new(&["zh-CN"]);
        let appearance = Appearance {
            theme: Theme::Dark,
            layout: CandidateLayout::Horizontal,
            background: Some("#112233".to_owned().try_into().unwrap()),
            highlight: Some("#fedcba".to_owned().try_into().unwrap()),
            ..Appearance::default()
        };
        panel.draw(page, 2.0, &appearance, false);

        let ([width, height], bytes) = panel.frame();
        let [(first, _), (second, _), ..] = panel.hit_regions() else {
            panic!("both candidate cells should be present");
        };
        assert_eq!(width, 304);
        assert_eq!(first.top(), second.top());
        assert_eq!(
            height,
            ((second.bottom() + crate::INSET + crate::FOOTER_HEIGHT) * 2.0).ceil() as u32
        );
        assert!(bytes.as_chunks::<4>().0.contains(&[0x33, 0x22, 0x11, 255]));
        assert!(bytes.as_chunks::<4>().0.contains(&[0xba, 0xdc, 0xfe, 255]));
        assert_eq!(
            panel.click(first.center().x * 2.0, first.center().y * 2.0),
            Some(PanelAction::Select(0))
        );
        let key = panel
            .click(second.center().x * 2.0, second.center().y * 2.0)
            .and_then(PanelAction::key)
            .unwrap();
        assert_eq!(session.process_key(key), KeyOutcome::Commit("乙".into()));
    }

    #[test]
    fn candidate_numbers_align_with_the_first_line_of_text() {
        let long = "你是谁 ".repeat(14);
        let source = format!(
            "name: alignment\nversion: 1\n...\n你是\ta\t3\n你是的缩水\ta\t2\n{long}\ta\t1\n"
        );
        let mut session = Engine::new(TableDictionary::parse(&source).unwrap(), 3)
            .unwrap()
            .new_session();
        session.process_key(KeyEvent::Char('a'));
        let mut panel = SoftwarePanel::new(&["zh-CN"]);
        let alignments = [
            NumberAlignment::Top,
            NumberAlignment::Center,
            NumberAlignment::Bottom,
        ];
        let render_cases = [CandidateLayout::Horizontal, CandidateLayout::Vertical]
            .into_iter()
            .flat_map(|layout| alignments.map(|alignment| (layout, alignment)));
        for (layout, number_alignment) in render_cases {
            panel.draw_compact(
                session.view().page.unwrap(),
                2.0,
                &Appearance {
                    layout,
                    number_alignment,
                    theme: Theme::Dark,
                    ..Appearance::default()
                },
                true,
                232.0,
            );
            let ([width, _], pixels) = panel.frame();
            let pixels = pixels.as_chunks::<4>().0;
            let regions = panel.hit_regions();
            assert_eq!(regions.len(), 3);
            assert!(regions[2].0.height() > crate::ROW_HEIGHT);
            for (index, &(row, _)) in regions.iter().enumerate() {
                let top = (row.top() * 2.0) as usize;
                let bottom = (row.bottom() * 2.0) as usize;
                let left = (row.left() * 2.0) as usize;
                let right = (row.right() * 2.0) as usize;
                let split = ((row.left() + crate::LABEL_LEFT) * 2.0) as usize;
                let first_line_bounds = |left, right| {
                    let mut lines = (top..bottom).map(|y| {
                        let start = y * width as usize;
                        (
                            y,
                            pixels[start + left..start + right]
                                .iter()
                                .any(|pixel| pixel[1] > 145 && pixel[2] > 120),
                        )
                    });
                    let first = lines.find(|&(_, visible)| visible).unwrap().0;
                    let last = lines
                        .take_while(|&(_, visible)| visible)
                        .last()
                        .map_or(first, |(y, _)| y);
                    Rangef::new(first as f32, last as f32)
                };
                let number = first_line_bounds(left, split);
                let text = first_line_bounds(split, right);
                let difference = match number_alignment {
                    NumberAlignment::Top => number.min - text.min,
                    NumberAlignment::Center => number.center() - text.center(),
                    NumberAlignment::Bottom => number.max - text.max,
                };
                assert!(
                    difference.abs() <= 3.0,
                    "{layout:?} {number_alignment:?} candidate {}: number {number:?}, text {text:?}",
                    index + 1
                );
            }
        }
    }

    #[test]
    fn long_candidates_wrap_without_changing_selection_keys() {
        let text = "我用 Python 分析数据，再用 Rust 整理结果".repeat(8);
        let source = format!("name: long\nversion: 1\n...\n{text}\ta\t2\n乙\ta\t1\n");
        let mut session = Engine::new(TableDictionary::parse(&source).unwrap(), 2)
            .unwrap()
            .new_session();
        session.process_key(KeyEvent::Char('a'));
        let mut panel = SoftwarePanel::new(&["zh-CN"]);
        for layout in [CandidateLayout::Horizontal, CandidateLayout::Vertical] {
            panel.draw(
                session.view().page.unwrap(),
                2.0,
                &Appearance {
                    layout,
                    ..Appearance::default()
                },
                false,
            );
            let regions = panel.hit_regions();
            let first = regions[0].0;
            let second = regions[1].0;
            assert!(first.height() > crate::ROW_HEIGHT);
            assert!(second.top() >= first.bottom());
            assert_eq!(
                panel.click(first.center().x * 2.0, first.center().y * 2.0),
                Some(PanelAction::Select(0))
            );
            assert_eq!(
                panel.click(second.center().x * 2.0, second.center().y * 2.0),
                Some(PanelAction::Select(1))
            );
        }
        let key = panel.hit_regions()[0].1.key().unwrap();
        assert_eq!(session.process_key(key), KeyOutcome::Commit(text));
    }
}
