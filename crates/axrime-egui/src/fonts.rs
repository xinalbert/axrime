use std::sync::{Arc, OnceLock};

use egui::{
    Color32, Context, FontData, FontDefinitions, FontFamily, FontId, Painter,
    text::{Galley, LayoutJob, TextFormat},
};
use fontdb::{Database, Family, Query};
use unic_langid::LanguageIdentifier;

const SIMPLIFIED: &[&str] = &[
    "Noto Sans CJK SC",
    "Source Han Sans SC",
    "Noto Sans SC",
    "Hiragino Sans GB",
    "PingFang SC",
    "Heiti SC",
    "Microsoft YaHei",
    "WenQuanYi Zen Hei",
    "Droid Sans Fallback",
];
const TAIWAN: &[&str] = &[
    "Noto Sans CJK TC",
    "Source Han Sans TC",
    "Source Han Sans TW",
    "Noto Sans TC",
    "Heiti TC",
    "PingFang TC",
    "Microsoft JhengHei",
];
const HONG_KONG: &[&str] = &[
    "Noto Sans CJK HK",
    "Source Han Sans HC",
    "Source Han Sans HK",
    "Noto Sans HK",
    "PingFang HK",
];
const JAPANESE: &[&str] = &[
    "Hiragino Sans",
    "Hiragino Kaku Gothic ProN",
    "Yu Gothic",
    "Meiryo",
    "Noto Sans CJK JP",
    "Source Han Sans JP",
    "Noto Sans JP",
    "Arial Unicode MS",
];

#[cfg(target_os = "macos")]
const SYSTEM_TEXT: &[&str] = &["Helvetica Neue", "Helvetica"];
#[cfg(target_os = "windows")]
const SYSTEM_TEXT: &[&str] = &["Segoe UI", "Arial"];
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const SYSTEM_TEXT: &[&str] = &["Noto Sans", "DejaVu Sans", "Liberation Sans"];

const SUPPLEMENTS: &[&[&str]] = &[
    &["Noto Sans Math", "STIX Two Math", "Cambria Math"],
    &["Noto Sans Symbols"],
    &["Noto Sans Symbols 2"],
    &["Apple Symbols", "Segoe UI Symbol"],
    &[
        "Apple SD Gothic Neo",
        "Malgun Gothic",
        "Noto Sans CJK KR",
        "Source Han Sans KR",
    ],
    &["BabelStone Han"],
    &["Unifont", "GNU Unifont"],
    &["Unifont Upper", "GNU Unifont Upper"],
];

const NERD_SYMBOLS: &str = "AxRime Symbols Nerd Font Mono";
const BUNDLED_FONTS: &[(&str, &[u8])] = &[
    (
        NERD_SYMBOLS,
        include_bytes!("../../../assets/fonts/SymbolsNerdFontMono-Regular.ttf"),
    ),
    (
        "AxRime JuliaMono",
        include_bytes!("../../../assets/fonts/JuliaMono-Regular.ttf"),
    ),
    (
        "AxRime Plangothic P1",
        include_bytes!("../../../assets/fonts/PlangothicP1-Regular.ttf"),
    ),
    (
        "AxRime Plangothic P2",
        include_bytes!("../../../assets/fonts/PlangothicP2-Regular.ttf"),
    ),
    (
        "AxRime GNU Unifont",
        include_bytes!("../../../assets/fonts/unifont.otf"),
    ),
    (
        "AxRime GNU Unifont Upper",
        include_bytes!("../../../assets/fonts/unifont_upper.otf"),
    ),
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum HanVariant {
    Simplified,
    Taiwan,
    HongKong,
    Japanese,
}

impl HanVariant {
    pub(crate) fn preferred(languages: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        let chinese = languages
            .into_iter()
            .filter_map(|tag| tag.as_ref().parse::<LanguageIdentifier>().ok())
            .find(|id| id.language.as_str() == "zh");
        let Some(chinese) = chinese else {
            return Self::Simplified;
        };
        let region = chinese.region.as_ref().map(|region| region.as_str());
        match (
            chinese.script.as_ref().map(|script| script.as_str()),
            region,
        ) {
            (Some("Hans"), _) => Self::Simplified,
            (_, Some("HK" | "MO")) => Self::HongKong,
            (Some("Hant"), _) | (_, Some("TW")) => Self::Taiwan,
            _ => Self::Simplified,
        }
    }

    fn platform_families(self) -> &'static [&'static str] {
        if cfg!(target_os = "macos") {
            match self {
                Self::Simplified => &["Hiragino Sans GB", "PingFang SC", "Heiti SC"],
                Self::Taiwan => &["PingFang TC", "Heiti TC"],
                Self::HongKong => &["PingFang HK"],
                Self::Japanese => &["Hiragino Sans", "Hiragino Kaku Gothic ProN"],
            }
        } else if cfg!(target_os = "windows") {
            match self {
                Self::Simplified => &["Microsoft YaHei", "DengXian", "SimSun"],
                Self::Taiwan | Self::HongKong => &["Microsoft JhengHei", "MingLiU"],
                Self::Japanese => &["Yu Gothic", "Meiryo"],
            }
        } else {
            &[]
        }
    }

    fn fonts(self, database: &Database) -> Option<&'static SystemFace> {
        static SC: OnceLock<Option<SystemFace>> = OnceLock::new();
        static TC: OnceLock<Option<SystemFace>> = OnceLock::new();
        static HK: OnceLock<Option<SystemFace>> = OnceLock::new();
        static JP: OnceLock<Option<SystemFace>> = OnceLock::new();
        let (cache, choices) = match self {
            Self::Simplified => (&SC, [SIMPLIFIED, TAIWAN, HONG_KONG]),
            Self::Taiwan => (&TC, [TAIWAN, HONG_KONG, SIMPLIFIED]),
            Self::HongKong => (&HK, [HONG_KONG, TAIWAN, SIMPLIFIED]),
            Self::Japanese => (&JP, [JAPANESE, SIMPLIFIED, TAIWAN]),
        };
        cache
            .get_or_init(|| {
                std::iter::once(self.platform_families())
                    .chain(choices)
                    .find_map(|families| first_face(database, families))
            })
            .as_ref()
    }
}

struct SystemFace {
    name: &'static str,
    bytes: FaceBytes,
    index: u32,
}

enum FaceBytes {
    Owned(Vec<u8>),
    #[cfg(target_os = "macos")]
    Mapped(memmap2::Mmap),
}

impl AsRef<[u8]> for FaceBytes {
    fn as_ref(&self) -> &[u8] {
        match self {
            Self::Owned(bytes) => bytes,
            #[cfg(target_os = "macos")]
            Self::Mapped(bytes) => bytes,
        }
    }
}

fn first_face(database: &Database, families: &[&'static str]) -> Option<SystemFace> {
    families.iter().find_map(|&name| {
        let id = face_id(database, name)?;
        #[cfg(target_os = "macos")]
        if let Some((bytes, index)) = map_system_face(database, id) {
            return Some(SystemFace {
                name,
                bytes: FaceBytes::Mapped(bytes),
                index,
            });
        }
        let (bytes, index) = copy_face(database, id)?;
        let bytes = FaceBytes::Owned(bytes);
        Some(SystemFace { name, bytes, index })
    })
}

fn face_id(database: &Database, name: &str) -> Option<fontdb::ID> {
    database.query(&Query {
        families: &[Family::Name(name)],
        ..Query::default()
    })
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn map_system_face(database: &Database, id: fontdb::ID) -> Option<(memmap2::Mmap, u32)> {
    use std::fs::File;
    use std::path::Path;

    let (source, index) = database.face_source(id)?;
    let path = match source {
        fontdb::Source::File(path) | fontdb::Source::SharedFile(path, _) => path,
        fontdb::Source::Binary(_) => return None,
    };
    let path = path.canonicalize().ok()?;
    if !path.starts_with(Path::new("/System/Library/Fonts")) {
        return None;
    }
    let file = File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    // SAFETY: the resolved file is on the read-only macOS system volume.
    let bytes = unsafe { memmap2::Mmap::map(&file) }.ok()?;
    ab_glyph::FontRef::try_from_slice_and_index(&bytes, index).ok()?;
    Some((bytes, index))
}

fn copy_face(database: &Database, id: fontdb::ID) -> Option<(Vec<u8>, u32)> {
    database.with_face_data(id, |bytes, index| {
        // egui panics if its glyph parser rejects a registered face.
        ab_glyph::FontRef::try_from_slice_and_index(bytes, index).ok()?;
        Some((bytes.to_vec(), index))
    })?
}

fn font_definitions(
    han: Option<&'static SystemFace>,
    text: Option<&'static SystemFace>,
    common: &'static [SystemFace],
    custom: Option<(&str, FontData)>,
) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    for face in han.into_iter().chain(text).chain(common) {
        let mut data = FontData::from_static(face.bytes.as_ref());
        data.index = face.index;
        fonts.font_data.insert(face.name.to_owned(), data.into());
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .push(face.name.to_owned());
        }
    }
    for &(name, bytes) in BUNDLED_FONTS {
        fonts
            .font_data
            .insert(name.to_owned(), FontData::from_static(bytes).into());
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .push(name.to_owned());
        }
    }
    let proportional = fonts.families.entry(FontFamily::Proportional).or_default();
    for face in text.into_iter().chain(han) {
        proportional.retain(|name| name != face.name);
        proportional.insert(0, face.name.to_owned());
    }
    if let Some((name, data)) = custom {
        fonts.font_data.insert(name.to_owned(), data.into());
        proportional.insert(0, name.to_owned());
    }
    let mut symbols = proportional.clone();
    symbols.retain(|name| name != NERD_SYMBOLS);
    symbols.insert(0, NERD_SYMBOLS.to_owned());
    fonts
        .families
        .insert(FontFamily::Name(NERD_SYMBOLS.into()), symbols);
    fonts
}

fn is_private_use(char: char) -> bool {
    matches!(char, '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..='\u{ffffd}' | '\u{100000}'..='\u{10fffd}')
}

pub(crate) fn layout_candidate(painter: &Painter, text: &str, width: f32) -> Arc<Galley> {
    let normal = FontId::proportional(15.0);
    if !text.contains(is_private_use) {
        return painter.layout(text.to_owned(), normal, Color32::PLACEHOLDER, width);
    }
    let symbols = FontFamily::Name(NERD_SYMBOLS.into());
    if !painter.fonts(|fonts| fonts.definitions().families.contains_key(&symbols)) {
        return painter.layout(text.to_owned(), normal, Color32::PLACEHOLDER, width);
    }
    // Private-use slots can refer to different images in different fonts.
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    let mut start = 0;
    let mut previous = text.starts_with(is_private_use);
    let format = |private_use| {
        let font = if private_use {
            FontId::new(normal.size, symbols.clone())
        } else {
            normal.clone()
        };
        TextFormat::simple(font, Color32::PLACEHOLDER)
    };
    for (index, char) in text.char_indices().skip(1) {
        let private_use = is_private_use(char);
        if private_use != previous {
            job.append(&text[start..index], 0.0, format(previous));
            start = index;
            previous = private_use;
        }
    }
    job.append(&text[start..], 0.0, format(previous));
    painter.layout_job(job)
}

/// Use installed fonts for proportional text and retain glyph fallbacks.
pub fn set_system_fonts(context: &Context, languages: impl IntoIterator<Item = impl AsRef<str>>) {
    set_candidate_fonts(context, HanVariant::preferred(languages), None);
}

pub(crate) fn database() -> &'static Database {
    static DATABASE: OnceLock<Database> = OnceLock::new();
    DATABASE.get_or_init(|| {
        let mut database = Database::new();
        database.load_system_fonts();
        database
    })
}

pub(crate) fn set_candidate_fonts(context: &Context, variant: HanVariant, name: Option<&str>) {
    static TEXT: OnceLock<Option<SystemFace>> = OnceLock::new();
    static COMMON: OnceLock<Vec<SystemFace>> = OnceLock::new();
    let database = database();
    let han = variant.fonts(database);
    let text = TEXT
        .get_or_init(|| first_face(database, SYSTEM_TEXT))
        .as_ref();
    let common = COMMON.get_or_init(|| {
        SUPPLEMENTS
            .iter()
            .filter_map(|families| first_face(database, families))
            .collect()
    });
    let custom = name
        .filter(|name| han.is_none_or(|face| !face.name.eq_ignore_ascii_case(name)))
        .and_then(|name| {
            let name = database.faces().find_map(|face| {
                face.families.iter().find_map(|(family, _)| {
                    family.eq_ignore_ascii_case(name).then_some(family.as_str())
                })
            })?;
            let (bytes, index) = copy_face(database, face_id(database, name)?)?;
            let mut data = FontData::from_owned(bytes);
            data.index = index;
            Some((name, data))
        });
    context.set_fonts(font_definitions(han, text, common, custom));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_preferences_choose_regional_han_glyphs() {
        assert_eq!(
            HanVariant::preferred(["en-US", "zh-TW", "zh-HK"]),
            HanVariant::Taiwan
        );
        assert_eq!(HanVariant::preferred(["zh-Hant-HK"]), HanVariant::HongKong);
        assert_eq!(
            HanVariant::preferred(["zh-Hans-HK"]),
            HanVariant::Simplified
        );
        assert_eq!(HanVariant::preferred(["en-US"]), HanVariant::Simplified);
    }

    #[test]
    fn bundled_glyphs_are_available_without_system_fonts() {
        let face = first_face(&Database::new(), SIMPLIFIED);
        assert!(face.is_none());
        let context = Context::default();
        context.set_fonts(font_definitions(None, None, &[], None));
        let _ = context.run(egui::RawInput::default(), |_| {});
        context.fonts_mut(|fonts| {
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                let font = egui::FontId::new(16.0, family);
                let blocks = [
                    '\u{2500}'..='\u{257f}',
                    '\u{2580}'..='\u{259f}',
                    '\u{2800}'..='\u{28ff}',
                ];
                let samples = "A汉𠠹𰻞𲎰あ한ㄱ∑⟎⟏\u{e0a3}\u{e0ba}\u{f0001}\u{1fb00}\u{1cc00}";
                for char in blocks.into_iter().flatten().chain(samples.chars()) {
                    assert!(
                        fonts.has_glyph(&font, char),
                        "missing U+{:04X}",
                        char as u32
                    );
                }
            }
        });
    }

    #[test]
    fn private_use_icons_take_priority_in_mixed_candidate_text() {
        let context = Context::default();
        context.set_fonts(font_definitions(None, None, &[], None));
        let _ = context.run(egui::RawInput::default(), |context| {
            let painter = context.layer_painter(egui::LayerId::background());
            let galley = layout_candidate(&painter, "汉\u{f000}\u{e0b0}あ", 150.0);
            let [han, icons, kana] = galley.job.sections.as_slice() else {
                panic!("expected three font runs");
            };
            assert_eq!(han.format.font_id.family, FontFamily::Proportional);
            assert_eq!(
                icons.format.font_id.family,
                FontFamily::Name(NERD_SYMBOLS.into())
            );
            assert_eq!(kana.format.font_id.family, FontFamily::Proportional);
            assert!(galley.mesh_bounds.is_positive());
        });
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn hiragino_precedes_other_simplified_fonts_when_installed() {
        let database = database();
        if first_face(database, &["Hiragino Sans GB"]).is_some() {
            assert_eq!(
                HanVariant::Simplified.fonts(database).unwrap().name,
                "Hiragino Sans GB"
            );
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn hiragino_system_file_uses_read_only_mapping() {
        use std::path::Path;

        let path = Path::new("/System/Library/Fonts/Hiragino Sans GB.ttc");
        if !path.is_file() {
            return;
        }
        let mut database = Database::new();
        database.load_font_file(path).unwrap();
        let face = first_face(&database, &["Hiragino Sans GB"]).unwrap();
        assert!(matches!(face.bytes, FaceBytes::Mapped(_)));
    }
}
