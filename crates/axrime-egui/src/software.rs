use axrime_config::Appearance;
use axrime_core::CandidatePage;
use egui::{Context, Pos2, RawInput, Rect, ViewportId};
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};

use crate::{Locale, PanelAction};

pub struct SoftwarePanel {
    context: Context,
    locale: Locale,
    renderer: EguiSoftwareRender,
    pixels: Vec<[u8; 4]>,
    regions: Vec<(Rect, PanelAction)>,
    scale: f32,
    size: [u32; 2],
}

impl SoftwarePanel {
    pub fn new(languages: &[&str]) -> Self {
        let context = Context::default();
        crate::set_system_fonts(&context, languages.iter().copied());
        Self {
            context,
            locale: Locale::new(languages.iter().copied()),
            renderer: EguiSoftwareRender::new(ColorFieldOrder::Bgra),
            pixels: Vec::new(),
            regions: Vec::new(),
            scale: 1.0,
            size: [0; 2],
        }
    }

    /// Render into a tightly packed, top-down BGRA buffer.
    pub fn draw(
        &mut self,
        page: CandidatePage<'_>,
        scale: f32,
        appearance: Appearance,
        system_dark: bool,
    ) {
        self.draw_page(page, scale, appearance, system_dark, false);
    }

    pub fn draw_with_transparent_corners(
        &mut self,
        page: CandidatePage<'_>,
        scale: f32,
        appearance: Appearance,
        system_dark: bool,
    ) {
        self.draw_page(page, scale, appearance, system_dark, true);
    }

    fn draw_page(
        &mut self,
        page: CandidatePage<'_>,
        scale: f32,
        appearance: Appearance,
        system_dark: bool,
        transparent_corners: bool,
    ) {
        self.scale = scale.clamp(1.0, 4.0);
        let points = crate::size(page, appearance.layout);
        let pixels = (points * self.scale).ceil();
        let [width, height] = [pixels.x as u32, pixels.y as u32];
        self.size = [width, height];
        self.pixels.resize(width as usize * height as usize, [0; 4]);
        self.pixels.fill([0; 4]);
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, points)),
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
        let output = self.context.run(input, |context| {
            self.regions = crate::candidates(
                context,
                page,
                &self.locale,
                appearance,
                system_dark,
                transparent_corners,
            );
        });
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
    use axrime_config::{CandidateLayout, Theme};
    use axrime_core::{Engine, KeyEvent, KeyOutcome, TableDictionary};

    use super::*;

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
            Appearance::default(),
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
            Appearance::default(),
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
            Appearance::default(),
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
        };
        panel.draw(page, 2.0, appearance, false);

        let ([width, height], bytes) = panel.frame();
        assert_eq!([width, height], [304, 126]);
        assert!(bytes.as_chunks::<4>().0.contains(&[0x33, 0x22, 0x11, 255]));
        assert!(bytes.as_chunks::<4>().0.contains(&[0xba, 0xdc, 0xfe, 255]));
        assert_eq!(panel.click(26.0, 40.0), Some(PanelAction::Select(0)));
        let second = panel.click(126.0, 40.0).and_then(PanelAction::key).unwrap();
        assert_eq!(session.process_key(second), KeyOutcome::Commit("乙".into()));
    }
}
