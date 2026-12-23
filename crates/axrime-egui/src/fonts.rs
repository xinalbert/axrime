use std::sync::OnceLock;

use egui::{Context, FontData, FontDefinitions, FontFamily};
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

const SUPPLEMENTS: &[&[&str]] = &[
    &["Noto Sans", "DejaVu Sans"],
    &["Noto Sans Math", "STIX Two Math", "Cambria Math"],
    &["Noto Sans Symbols"],
    &["Noto Sans Symbols 2"],
    &["Apple Symbols", "Segoe UI Symbol"],
    &["BabelStone Han"],
    &["Unifont", "GNU Unifont"],
    &["Unifont Upper", "GNU Unifont Upper"],
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum HanVariant {
    Simplified,
    Taiwan,
    HongKong,
}

impl HanVariant {
    fn preferred(languages: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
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

    fn fonts(self, database: &Database) -> Option<&'static SystemFace> {
        static SC: OnceLock<Option<SystemFace>> = OnceLock::new();
        static TC: OnceLock<Option<SystemFace>> = OnceLock::new();
        static HK: OnceLock<Option<SystemFace>> = OnceLock::new();
        let (cache, choices) = match self {
            Self::Simplified => (&SC, [SIMPLIFIED, TAIWAN, HONG_KONG]),
            Self::Taiwan => (&TC, [TAIWAN, HONG_KONG, SIMPLIFIED]),
            Self::HongKong => (&HK, [HONG_KONG, TAIWAN, SIMPLIFIED]),
        };
        cache
            .get_or_init(|| {
                choices
                    .into_iter()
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

fn font_definitions(faces: impl IntoIterator<Item = &'static SystemFace>) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    for face in faces {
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
    fonts
}

pub(crate) fn database() -> &'static Database {
    static DATABASE: OnceLock<Database> = OnceLock::new();
    DATABASE.get_or_init(|| {
        let mut database = Database::new();
        database.load_system_fonts();
        database
    })
}

/// Add installed CJK and symbol faces after egui's built-in fonts.
///
/// The first preferred Chinese language selects regional Han glyph forms.
/// Installed faces are discovered once per process.
pub fn set_system_fonts(context: &Context, languages: impl IntoIterator<Item = impl AsRef<str>>) {
    static COMMON: OnceLock<Vec<SystemFace>> = OnceLock::new();
    let database = database();
    let han = HanVariant::preferred(languages).fonts(database);
    let common = COMMON.get_or_init(|| {
        SUPPLEMENTS
            .iter()
            .filter_map(|families| first_face(database, families))
            .collect()
    });
    context.set_fonts(font_definitions(han.into_iter().chain(common)));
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
    fn empty_font_database_leaves_default_fonts_usable() {
        let face = first_face(&Database::new(), SIMPLIFIED);
        assert!(face.is_none());
        assert_eq!(font_definitions(None), FontDefinitions::default());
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
