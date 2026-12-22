//! Shared settings service for the CLI, browser settings page, and input adapters.

#![forbid(unsafe_code)]

mod snapshot;

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use schemars::{JsonSchema, Schema};
use serde::{Deserialize, Serialize};
use serde_yaml_ng::Value;
use thiserror::Error;
use yaml_edit::{Mapping, YamlFile};

pub use snapshot::SettingsSnapshot;

pub const DEFAULT_CANDIDATE_COUNT: usize = 5;
const MIN_CANDIDATE_COUNT: usize = 1;
const MAX_CANDIDATE_COUNT: usize = 9;
const VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct Settings {
    #[schemars(range(min = VERSION, max = VERSION))]
    version: u32,
    pub input: Input,
    pub appearance: Appearance,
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

    fn parse(source: &str) -> Result<Self, Error> {
        let settings = serde_yaml_ng::from_str::<Option<Self>>(source)?.unwrap_or_default();
        if settings.version != VERSION {
            return Err(Error::Version(settings.version));
        }
        validate_candidate_count(settings.input.candidate_count)?;
        Ok(settings)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct Input {
    #[schemars(range(min = MIN_CANDIDATE_COUNT, max = MAX_CANDIDATE_COUNT))]
    pub candidate_count: usize,
}

impl Default for Input {
    fn default() -> Self {
        Self {
            candidate_count: DEFAULT_CANDIDATE_COUNT,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct Appearance {
    pub theme: Theme,
    pub layout: CandidateLayout,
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
    #[error(
        "input.candidate_count must be between {MIN_CANDIDATE_COUNT} and {MAX_CANDIDATE_COUNT}, got {0}"
    )]
    CandidateCount(usize),
    #[error("candidate count changed to {0}; reload the settings before saving")]
    Conflict(usize),
    #[error("candidate appearance changed; reload the settings before saving")]
    AppearanceConflict,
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
        validate_candidate_count(count)?;
        let parent = self
            .path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent).map_err(|source| self.io_error(source))?;
        let mut lock_path = self.path.as_os_str().to_owned();
        lock_path.push(".lock");
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(lock_path)
            .map_err(|source| self.io_error(source))?;
        fs2::FileExt::lock_exclusive(&lock).map_err(|source| self.io_error(source))?;

        let source = self.read_source()?;
        let current = source
            .as_deref()
            .map_or_else(|| Ok(Settings::default()), Settings::parse)?;
        if expected_count.is_some_and(|expected| expected != current.input.candidate_count) {
            return Err(Error::Conflict(current.input.candidate_count));
        }
        let mut settings = current;
        settings.input.candidate_count = count;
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
            Some(source) => edit_yaml(&source, current, settings)?,
            None => settings.to_yaml()?,
        };
        self.replace_source(parent, &updated)?;
        Ok(settings)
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

fn edit_yaml(source: &str, current: Settings, settings: Settings) -> Result<String, Error> {
    let yaml: YamlFile = source.parse().map_err(|_| Error::Edit)?;
    let mut expected: Value = serde_yaml_ng::from_str(source)?;
    let updated = if let Some(root) = yaml.document().and_then(|doc| doc.as_mapping()) {
        if settings.input != current.input {
            let count = settings.input.candidate_count;
            section(&root, "input")?.set("candidate_count", count as i64);
            expected["input"]["candidate_count"] = serde_yaml_ng::to_value(count)?;
        }
        if settings.appearance != current.appearance {
            let old = serde_yaml_ng::to_value(current.appearance)?;
            let new = serde_yaml_ng::to_value(settings.appearance)?;
            let appearance = section(&root, "appearance")?;
            for key in ["theme", "layout", "background", "highlight"] {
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

    if Settings::parse(&updated)? != settings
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
