use egui::{Color32, ColorImage};
use swash::{
    FontRef, GlyphId,
    scale::{Render, ScaleContext, Source, StrikeWith, image::Content},
    shape::ShapeContext,
};

const NOTO_COLOR_EMOJI: &[u8] = include_bytes!("../../../../assets/fonts/NotoColorEmoji.ttf");

pub(super) fn rasterize(text: &str) -> Option<ColorImage> {
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    if let Some(image) = rasterize_installed(text) {
        return Some(image);
    }
    rasterize_bundled(text)
}

fn rasterize_bundled(text: &str) -> Option<ColorImage> {
    // Noto's keycap ligatures match the base plus U+20E3 in swash.
    let keycap = text
        .strip_suffix("\u{fe0f}\u{20e3}")
        .filter(|base| matches!(base.as_bytes(), [b'0'..=b'9' | b'#' | b'*']))
        .map(|base| format!("{base}\u{20e3}"));
    let font = FontRef::from_index(NOTO_COLOR_EMOJI, 0)?;
    rasterize_font(font, keycap.as_deref().unwrap_or(text))
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn rasterize_installed(text: &str) -> Option<ColorImage> {
    use fontdb::{Family, Query};
    use std::sync::OnceLock;

    #[cfg(target_os = "windows")]
    const FAMILIES: &[&str] = &["Segoe UI Emoji"];
    #[cfg(target_os = "linux")]
    const FAMILIES: &[&str] = &["Noto Color Emoji", "Twemoji Mozilla", "EmojiOne Color"];

    static FACES: OnceLock<Vec<(Vec<u8>, u32)>> = OnceLock::new();
    let faces = FACES.get_or_init(|| {
        let database = crate::fonts::database();
        FAMILIES
            .iter()
            .filter_map(|name| {
                let id = database.query(&Query {
                    families: &[Family::Name(name)],
                    ..Query::default()
                })?;
                database.with_face_data(id, |bytes, index| (bytes.to_vec(), index))
            })
            .collect()
    });
    faces.iter().find_map(|(bytes, index)| {
        rasterize_font(FontRef::from_index(bytes, *index as usize)?, text)
    })
}

fn rasterize_font(font: FontRef<'_>, text: &str) -> Option<ColorImage> {
    let glyph = emoji_glyph(font, text)?;
    let mut scale = ScaleContext::new();
    let image = Render::new(&[
        Source::ColorBitmap(StrikeWith::BestFit),
        Source::ColorOutline(0),
    ])
    .render(&mut scale.builder(font).size(64.0).build(), glyph)?;
    let [width, height] = [
        image.placement.width as usize,
        image.placement.height as usize,
    ];
    let side = width.max(height);
    if image.content != Content::Color
        || width == 0
        || height == 0
        || image.data.len() != width * height * 4
    {
        return None;
    }
    let outline = matches!(image.source, Source::ColorOutline(_));
    let mut result = ColorImage::filled([side, side], Color32::TRANSPARENT);
    let left = (side - width) / 2;
    let top = (side - height) / 2;
    for (y, row) in image.data.chunks_exact(width * 4).enumerate() {
        let start = (top + y) * side + left;
        for (pixel, rgba) in result.pixels[start..start + width]
            .iter_mut()
            .zip(row.as_chunks::<4>().0)
        {
            let [r, g, b, a] = *rgba;
            // Color layers are composited by swash. Embedded PNG strikes are straight RGBA.
            *pixel = if outline {
                Color32::from_rgba_premultiplied(r, g, b, a)
            } else {
                Color32::from_rgba_unmultiplied(r, g, b, a)
            };
        }
    }
    result
        .pixels
        .iter()
        .any(|pixel| pixel.a() != 0)
        .then_some(result)
}

fn emoji_glyph(font: FontRef<'_>, text: &str) -> Option<GlyphId> {
    let mut shape = ShapeContext::new();
    let mut shaper = shape.builder(font).build();
    shaper.add_str(text);
    let mut glyphs = Vec::new();
    shaper.shape_with(|cluster| glyphs.extend(cluster.glyphs.iter().map(|glyph| glyph.id)));
    match glyphs.as_slice() {
        [id] if *id != 0 => Some(*id),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_font_renders_emoji_sequences_as_color() {
        for text in ["🦊", "🇯🇵", "1️⃣", "🧑‍🩰", "👩🏽‍❤️‍💋‍👩🏻", "🛘"]
        {
            let image = rasterize_bundled(text).unwrap_or_else(|| panic!("missing {text}"));
            assert!(image.pixels.iter().any(|pixel| {
                pixel.a() != 0 && (pixel.r() != pixel.g() || pixel.g() != pixel.b())
            }));
        }
        assert!(rasterize_bundled("普通文字").is_none());
    }
}
