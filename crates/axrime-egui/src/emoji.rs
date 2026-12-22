use std::io::Cursor;

use egui::{ColorImage, Context, Id, TextureHandle, TextureId, TextureOptions};

pub(crate) fn texture(context: &Context, text: &str) -> Option<TextureId> {
    let bytes: &[u8] = match text {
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
    };

    let id = Id::new(("emoji", text));
    if let Some(texture) = context.data(|data| data.get_temp::<TextureHandle>(id)) {
        return Some(texture.id());
    }
    let texture = context.load_texture(text, decode(bytes)?, TextureOptions::LINEAR);
    let texture_id = texture.id();
    context.data_mut(|data| data.insert_temp(id, texture));
    Some(texture_id)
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
