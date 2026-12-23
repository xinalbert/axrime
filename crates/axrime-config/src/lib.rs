//! Shared settings service for the CLI, browser settings page, and input adapters.

#![forbid(unsafe_code)]

mod learning;
mod snapshot;

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use axrime_core::{LearningError, PersonalDictionary, PersonalDictionaryError};
use schemars::{JsonSchema, Schema};
use serde::{Deserialize, Serialize};
use serde_yaml_ng::Value;
use thiserror::Error;
use yaml_edit::{Mapping, YamlFile};

pub use learning::LearningCache;
pub use snapshot::SettingsSnapshot;

pub const DEFAULT_CANDIDATE_COUNT: usize = 5;
const MIN_CANDIDATE_COUNT: usize = 1;
const MAX_CANDIDATE_COUNT: usize = 9;
const VERSION: u32 = 1;

#[derive(Clone, Debug, Deserialize, JsonSchema, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct Settings {
    #[schemars(range(min = VERSION, max = VERSION))]
    version: u32,
    pub input: Input,
    pub appearance: Appearance,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum SettingsField {
    CandidateCount,
    LearnFromSelection,
    PinyinLayout,
    Theme,
    Layout,
    NumberAlignment,
    FontFamily,
    Background,
    Highlight,
}

#[derive(Serialize)]
pub struct SettingsMergePreview {
    incoming: Settings,
    fields: Vec<SettingsField>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: VERSION,
            input: Input::default(),
            appearance: Appearance::default(),
        }
    }
}

impl Settings {
    pub fn schema() -> Schema {
        schemars::schema_for!(Self)
    }

    pub fn to_yaml(&self) -> Result<String, Error> {
        Ok(serde_yaml_ng::to_string(self)?)
    }

    /// Parse a portable settings backup. An explicit version and a managed section
    /// distinguish a backup from unrelated YAML that would otherwise load as defaults.
    pub fn from_backup_yaml(source: &str) -> Result<Self, Error> {
        serde_yaml_ng::from_value::<Self>(Self::backup_document(source)?)?.validate()
    }

    /// Preserve field presence so a partial backup can only offer explicit values.
    pub fn preview_merge_yaml(source: &str) -> Result<SettingsMergePreview, Error> {
        use SettingsField::*;

        let document = Self::backup_document(source)?;
        let fields = [
            ("input", "candidate_count", CandidateCount),
            ("input", "learn_from_selection", LearnFromSelection),
            ("input", "pinyin_layout", PinyinLayout),
            ("appearance", "theme", Theme),
            ("appearance", "layout", Layout),
            ("appearance", "number_alignment", NumberAlignment),
            ("appearance", "font_family", FontFamily),
            ("appearance", "background", Background),
            ("appearance", "highlight", Highlight),
        ]
        .into_iter()
        .filter_map(|(section, field, name)| document.get(section)?.get(field).map(|_| name))
        .collect();
        let incoming = serde_yaml_ng::from_value::<Self>(document)?.validate()?;
        Ok(SettingsMergePreview { incoming, fields })
    }

    fn backup_document(source: &str) -> Result<Value, Error> {
        let document: Value = serde_yaml_ng::from_str(source)?;
        if document.get("version").is_none()
            || (document.get("input").is_none() && document.get("appearance").is_none())
        {
            return Err(Error::BackupFormat);
        }
        Ok(document)
    }

    fn parse(source: &str) -> Result<Self, Error> {
        serde_yaml_ng::from_str::<Option<Self>>(source)?
            .unwrap_or_default()
            .validate()
    }

    fn validate(self) -> Result<Self, Error> {
        if self.version != VERSION {
            return Err(Error::Version(self.version));
        }
        validate_candidate_count(self.input.candidate_count)?;
        Ok(self)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct Input {
    #[schemars(range(min = MIN_CANDIDATE_COUNT, max = MAX_CANDIDATE_COUNT))]
    pub candidate_count: usize,
    pub learn_from_selection: bool,
    pub pinyin_layout: PinyinLayout,
}

impl Default for Input {
    fn default() -> Self {
        Self {
            candidate_count: DEFAULT_CANDIDATE_COUNT,
            learn_from_selection: true,
            pinyin_layout: PinyinLayout::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PinyinLayout {
    #[default]
    Full,
    Flypy,
}

impl From<PinyinLayout> for axrime_core::PinyinLayout {
    fn from(layout: PinyinLayout) -> Self {
        match layout {
            PinyinLayout::Full => Self::Full,
            PinyinLayout::Flypy => Self::Flypy,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, JsonSchema, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct Appearance {
    pub theme: Theme,
    pub layout: CandidateLayout,
    pub number_alignment: NumberAlignment,
    pub font_family: Option<String>,
    pub background: Option<HexColor>,
    pub highlight: Option<HexColor>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    pub fn is_dark(self, system_dark: bool) -> bool {
        match self {
            Self::System => system_dark,
            Self::Light => false,
            Self::Dark => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CandidateLayout {
    #[default]
    Vertical,
    Horizontal,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NumberAlignment {
    Top,
    #[default]
    Center,
    Bottom,
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, Serialize, PartialEq, Eq)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String")]
pub struct HexColor([u8; 3]);

impl HexColor {
    pub fn rgb(self) -> [u8; 3] {
        self.0
    }
}

impl TryFrom<String> for HexColor {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.len() != 7
            || !value.starts_with('#')
            || !value[1..].bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err("expected a color in #RRGGBB format");
        }
        let rgb = u32::from_str_radix(&value[1..], 16).map_err(|_| "invalid hex color")?;
        let [_, red, green, blue] = rgb.to_be_bytes();
        Ok(Self([red, green, blue]))
    }
}

impl From<HexColor> for String {
    fn from(color: HexColor) -> Self {
        let [r, g, b] = color.rgb();
        format!("#{r:02x}{g:02x}{b:02x}")
    }
}

#[derive(Debug, Error)]
pub enum Error {
    #[error("could not locate the user configuration directory")]
    NoConfigDirectory,
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("invalid YAML: {0}")]
    Yaml(#[from] serde_yaml_ng::Error),
    #[error("unsupported settings format version {0}")]
    Version(u32),
    #[error("expected an AxRime backup with a version and an input or appearance section")]
    BackupFormat,
    #[error(transparent)]
    PersonalDictionary(#[from] PersonalDictionaryError),
    #[error("the personal dictionary changed after it was loaded")]
    PersonalDictionaryConflict,
    #[error(transparent)]
    Learning(#[from] LearningError),
    #[error("learned frequency database: {0}")]
    LearningDatabase(#[from] rusqlite::Error),
    #[error("unsupported learned frequency database version {0}")]
    LearningDatabaseVersion(i64),
    #[error("learned frequencies or the learning setting changed after they were loaded")]
    LearningConflict,
    #[error(
        "input.candidate_count must be between {MIN_CANDIDATE_COUNT} and {MAX_CANDIDATE_COUNT}, got {0}"
    )]
    CandidateCount(usize),
    #[error("candidate count changed to {0}; reload the settings before saving")]
    Conflict(usize),
    #[error("candidate appearance changed; reload the settings before saving")]
    AppearanceConflict,
    #[error("pinyin layout changed; reload the settings before saving")]
    PinyinLayoutConflict,
    #[error("could not update the settings without rewriting other YAML content")]
    Edit,
}

pub fn validate_candidate_count(count: usize) -> Result<(), Error> {
    if (MIN_CANDIDATE_COUNT..=MAX_CANDIDATE_COUNT).contains(&count) {
        Ok(())
    } else {
        Err(Error::CandidateCount(count))
    }
}

#[derive(Debug)]
pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn for_user() -> Result<Self, Error> {
        if let Some(path) = std::env::var_os("AXRIME_CONFIG_FILE").filter(|path| !path.is_empty()) {
            return Ok(Self::new(path.into()));
        }
        let path = dirs::config_dir().ok_or(Error::NoConfigDirectory)?;
        Ok(Self::new(path.join("AxRime").join("config.yaml")))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Optional full-pinyin dictionary selected for the input method on this profile.
    pub fn pinyin_dictionary_path(&self) -> PathBuf {
        self.path_with_suffix(".pinyin.dict.yaml")
    }

    fn path_with_suffix(&self, suffix: &str) -> PathBuf {
        let mut path = self.path.as_os_str().to_owned();
        path.push(suffix);
        path.into()
    }

    pub fn personal_dictionary_path(&self) -> PathBuf {
        self.path_with_suffix(".personal.yaml")
    }

    pub fn personal_dictionary(&self) -> Result<PersonalDictionary, Error> {
        SettingsStore::new(self.personal_dictionary_path())
            .read_source()?
            .as_deref()
            .map_or_else(
                || Ok(PersonalDictionary::default()),
                |source| Ok(PersonalDictionary::parse(source)?),
            )
    }

    pub fn update_personal_dictionary(
        &self,
        dictionary: PersonalDictionary,
        expected: &PersonalDictionary,
    ) -> Result<PersonalDictionary, Error> {
        let dictionary = dictionary.validate()?;
        let store = SettingsStore::new(self.personal_dictionary_path());
        let (parent, _lock) = store.write_lock()?;
        let current = self.personal_dictionary()?;
        if &current != expected {
            return Err(Error::PersonalDictionaryConflict);
        }
        if dictionary != current {
            store.replace_source(parent, &dictionary.to_yaml()?)?;
        }
        Ok(dictionary)
    }

    /// Merge a newly composed phrase into the editable personal dictionary.
    pub fn record_personal_phrase(&self, text: &str, code: &str) -> Result<(), Error> {
        let (_, _settings_lock) = self.write_lock()?;
        if !self.read()?.input.learn_from_selection {
            return Ok(());
        }
        let store = SettingsStore::new(self.personal_dictionary_path());
        let (parent, _lock) = store.write_lock()?;
        let mut dictionary = self.personal_dictionary()?;
        if dictionary.insert(text, code)? {
            store.replace_source(parent, &dictionary.to_yaml()?)?;
        }
        Ok(())
    }

    /// Remove a candidate's exact text and code from both user stores.
    pub fn remove_user_candidate(&self, text: &str, code: &str) -> Result<bool, Error> {
        let (_, _settings_lock) = self.write_lock()?;
        let personal_store = SettingsStore::new(self.personal_dictionary_path());
        let (personal_parent, _personal_lock) = personal_store.write_lock()?;
        let mut personal = self.personal_dictionary()?;
        let personal_removed = personal.remove(text, code);
        // Write frequencies first so a failed personal write leaves the word available to retry.
        let learning_removed = self.remove_learned_candidate(text, code)?;
        if personal_removed {
            personal_store.replace_source(personal_parent, &personal.to_yaml()?)?;
        }
        Ok(personal_removed || learning_removed)
    }

    pub fn read(&self) -> Result<Settings, Error> {
        self.read_source()?
            .as_deref()
            .map_or_else(|| Ok(Settings::default()), Settings::parse)
    }

    /// Read the candidate count, retaining the session's current value on read errors.
    pub fn candidate_count(&self) -> Option<usize> {
        self.read()
            .ok()
            .map(|settings| settings.input.candidate_count)
    }

    /// Set just the managed field. An expected value protects a GUI draft from stale writes.
    pub fn set_candidate_count(
        &self,
        count: usize,
        expected: Option<usize>,
    ) -> Result<Settings, Error> {
        self.update(count, expected, None)
    }

    /// Update candidate settings atomically, checking the values loaded by the settings page.
    pub fn update(
        &self,
        count: usize,
        expected_count: Option<usize>,
        appearance: Option<(Appearance, Appearance)>,
    ) -> Result<Settings, Error> {
        self.update_with_learning(count, expected_count, appearance, None)
    }

    pub fn update_with_learning(
        &self,
        count: usize,
        expected_count: Option<usize>,
        appearance: Option<(Appearance, Appearance)>,
        learning: Option<(bool, bool)>,
    ) -> Result<Settings, Error> {
        self.update_with_input(count, expected_count, appearance, learning, None)
    }

    pub fn update_with_input(
        &self,
        count: usize,
        expected_count: Option<usize>,
        appearance: Option<(Appearance, Appearance)>,
        learning: Option<(bool, bool)>,
        pinyin_layout: Option<(PinyinLayout, PinyinLayout)>,
    ) -> Result<Settings, Error> {
        validate_candidate_count(count)?;
        let (parent, _lock) = self.write_lock()?;

        let source = self.read_source()?;
        let current = source
            .as_deref()
            .map_or_else(|| Ok(Settings::default()), Settings::parse)?;
        if expected_count.is_some_and(|expected| expected != current.input.candidate_count) {
            return Err(Error::Conflict(current.input.candidate_count));
        }
        let mut settings = current.clone();
        settings.input.candidate_count = count;
        if let Some((value, expected)) = learning {
            if expected != current.input.learn_from_selection {
                return Err(Error::LearningConflict);
            }
            settings.input.learn_from_selection = value;
        }
        if let Some((value, expected)) = pinyin_layout {
            if expected != current.input.pinyin_layout {
                return Err(Error::PinyinLayoutConflict);
            }
            settings.input.pinyin_layout = value;
        }
        if let Some((value, expected)) = appearance {
            if expected != current.appearance {
                return Err(Error::AppearanceConflict);
            }
            settings.appearance = value;
        }
        if source.is_some() && settings == current {
            return Ok(current);
        }

        let updated = match source {
            Some(source) => edit_yaml(&source, &current, &settings)?,
            None => settings.to_yaml()?,
        };
        self.replace_source(parent, &updated)?;
        Ok(settings)
    }

    fn write_lock(&self) -> Result<(&Path, fs::File), Error> {
        let parent = self
            .path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent).map_err(|source| self.io_error(source))?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.path_with_suffix(".lock"))
            .map_err(|source| self.io_error(source))?;
        fs2::FileExt::lock_exclusive(&lock).map_err(|source| self.io_error(source))?;
        Ok((parent, lock))
    }

    fn replace_source(&self, parent: &Path, updated: &str) -> Result<(), Error> {
        let mut pending =
            tempfile::NamedTempFile::new_in(parent).map_err(|source| self.io_error(source))?;
        if let Ok(metadata) = fs::metadata(&self.path) {
            pending
                .as_file()
                .set_permissions(metadata.permissions())
                .map_err(|source| self.io_error(source))?;
        }
        pending
            .write_all(updated.as_bytes())
            .and_then(|()| pending.as_file().sync_all())
            .map_err(|source| self.io_error(source))?;
        const ERROR_SHARING_VIOLATION: i32 = 32;
        let mut retries = 4;
        loop {
            match pending.persist(&self.path) {
                Ok(_) => return Ok(()),
                Err(error)
                    if cfg!(windows)
                        && retries > 0
                        && (error.error.kind() == io::ErrorKind::PermissionDenied
                            || error.error.raw_os_error() == Some(ERROR_SHARING_VIOLATION)) =>
                {
                    // A concurrent reader can briefly prevent replacing the destination.
                    pending = error.file;
                    retries -= 1;
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(error) => return Err(self.io_error(error.error)),
            }
        }
    }

    fn read_source(&self) -> Result<Option<String>, Error> {
        match fs::read_to_string(&self.path) {
            Ok(source) => Ok(Some(source)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(self.io_error(source)),
        }
    }

    fn io_error(&self, source: io::Error) -> Error {
        Error::Io {
            path: self.path.clone(),
            source,
        }
    }
}

fn edit_yaml(source: &str, current: &Settings, settings: &Settings) -> Result<String, Error> {
    let yaml: YamlFile = source.parse().map_err(|_| Error::Edit)?;
    let mut expected: Value = serde_yaml_ng::from_str(source)?;
    let updated = if let Some(root) = yaml.document().and_then(|doc| doc.as_mapping()) {
        if settings.input.candidate_count != current.input.candidate_count {
            let count = settings.input.candidate_count;
            section(&root, "input")?.set("candidate_count", count as i64);
            expected["input"]["candidate_count"] = serde_yaml_ng::to_value(count)?;
        }
        if settings.input.learn_from_selection != current.input.learn_from_selection {
            let enabled = settings.input.learn_from_selection;
            section(&root, "input")?.set("learn_from_selection", enabled);
            expected["input"]["learn_from_selection"] = Value::Bool(enabled);
        }
        if settings.input.pinyin_layout != current.input.pinyin_layout {
            let value = serde_yaml_ng::to_value(settings.input.pinyin_layout)?;
            section(&root, "input")?.set("pinyin_layout", value.as_str().ok_or(Error::Edit)?);
            expected["input"]["pinyin_layout"] = value;
        }
        if settings.appearance != current.appearance {
            let old = serde_yaml_ng::to_value(&current.appearance)?;
            let new = serde_yaml_ng::to_value(&settings.appearance)?;
            let appearance = section(&root, "appearance")?;
            for key in [
                "theme",
                "layout",
                "number_alignment",
                "font_family",
                "background",
                "highlight",
            ] {
                if new[key] != old[key] {
                    appearance.set(key, new[key].as_str());
                    expected["appearance"][key] = new[key].clone();
                }
            }
        }
        yaml.to_string()
    } else if source.lines().all(|line| {
        let line = line.trim();
        line.is_empty() || line.starts_with('#')
    }) {
        let separator = if source.is_empty() || source.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        let defaults = settings.to_yaml()?;
        expected = serde_yaml_ng::from_str(&defaults)?;
        format!("{source}{separator}{defaults}")
    } else {
        return Err(Error::Edit);
    };

    if Settings::parse(&updated)? != *settings
        || serde_yaml_ng::from_str::<Value>(&updated)? != expected
    {
        return Err(Error::Edit);
    }
    Ok(updated)
}

fn section(root: &Mapping, key: &str) -> Result<Mapping, Error> {
    if root.get(key).is_none() {
        root.set(key, Mapping::new());
    }
    root.get_mapping(key).ok_or(Error::Edit)
}
