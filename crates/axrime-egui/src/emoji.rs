use std::io::Cursor;
use std::sync::Arc;

use axrime_core::{Candidate, MatchKind};
use egui::{ColorImage, Context, Id, TextureHandle, TextureId, TextureOptions};

type Rasterizer = Arc<dyn Fn(&str) -> Option<ColorImage> + Send + Sync>;

#[cfg(all(feature = "software", any(target_os = "linux", target_os = "windows")))]
mod system;

#[cfg(feature = "software")]
pub(crate) fn set_rasterizer(
    context: &Context,
    rasterize: impl Fn(&str) -> Option<ColorImage> + Send + Sync + 'static,
) {
    context.data_mut(|data| {
        data.insert_temp::<Rasterizer>(Id::NULL, Arc::new(rasterize));
    });
}

pub(crate) fn texture(context: &Context, candidate: &Candidate) -> Option<TextureId> {
    let text = &*candidate.text;
    let fallback = portable_png(text);
    let unicode_scalar = candidate.match_kind == MatchKind::Utility
        && candidate.code.starts_with("u+")
        && !text.is_ascii();
    if fallback.is_none() && candidate.match_kind != MatchKind::Emoji && !unicode_scalar {
        return None;
    }

    let id = Id::new(("emoji", text));
    if let Some(texture) = context.data(|data| data.get_temp::<TextureHandle>(id)) {
        return Some(texture.id());
    }
    let system_image = context
        .data(|data| data.get_temp::<Rasterizer>(Id::NULL))
        .and_then(|rasterize| rasterize(text));
    #[cfg(all(feature = "software", any(target_os = "linux", target_os = "windows")))]
    let system_image = system_image.or_else(|| system::rasterize(text));
    let image = system_image.or_else(|| fallback.and_then(decode))?;
    let texture = context.load_texture(text, image, TextureOptions::LINEAR);
    let texture_id = texture.id();
    context.data_mut(|data| data.insert_temp(id, texture));
    Some(texture_id)
}

fn portable_png(text: &str) -> Option<&'static [u8]> {
    Some(match text {
        "😀" => include_bytes!("../twemoji/1f600.png"),
        "😄" => include_bytes!("../twemoji/1f604.png"),
        "🤣" => include_bytes!("../twemoji/1f923.png"),
        "😂" => include_bytes!("../twemoji/1f602.png"),
        "😊" => include_bytes!("../twemoji/1f60a.png"),
        "🙂" => include_bytes!("../twemoji/1f642.png"),
        "😢" => include_bytes!("../twemoji/1f622.png"),
        "😭" => include_bytes!("../twemoji/1f62d.png"),
        "😡" => include_bytes!("../twemoji/1f621.png"),
        "😍" => include_bytes!("../twemoji/1f60d.png"),
        "❤️" | "❤" => include_bytes!("../twemoji/2764.png"),
        "👍" => include_bytes!("../twemoji/1f44d.png"),
        "👏" => include_bytes!("../twemoji/1f44f.png"),
        "🎉" => include_bytes!("../twemoji/1f389.png"),
        "🎂" => include_bytes!("../twemoji/1f382.png"),
        "🐱" => include_bytes!("../twemoji/1f431.png"),
        "🐶" => include_bytes!("../twemoji/1f436.png"),
        "☕" => include_bytes!("../twemoji/2615.png"),
        "🕒" => include_bytes!("../twemoji/1f552.png"),
        "🍜" => include_bytes!("../twemoji/1f35c.png"),
        "🚀" => include_bytes!("../twemoji/1f680.png"),
        "🔥" => include_bytes!("../twemoji/1f525.png"),
        "💯" => include_bytes!("../twemoji/1f4af.png"),
        "😴" => include_bytes!("../twemoji/1f634.png"),
        "🤔" => include_bytes!("../twemoji/1f914.png"),
        "✅" => include_bytes!("../twemoji/2705.png"),
        "🙏" => include_bytes!("../twemoji/1f64f.png"),
        "💪" => include_bytes!("../twemoji/1f4aa.png"),
        _ => return None,
    })
}

fn decode(bytes: &[u8]) -> Option<ColorImage> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let output = reader.next_frame(&mut buffer).ok()?;
    let size = [output.width as usize, output.height as usize];
    let pixels = &buffer[..output.buffer_size()];
    match output.color_type {
        png::ColorType::Rgba => Some(ColorImage::from_rgba_unmultiplied(size, pixels)),
        png::ColorType::Rgb => Some(ColorImage::from_rgb(size, pixels)),
        _ => None,
    }
}
