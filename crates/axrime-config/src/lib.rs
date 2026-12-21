//! Shared settings service for the CLI, browser settings page, and input adapters.

#![forbid(unsafe_code)]

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use schemars::{JsonSchema, Schema};
use serde::{Deserialize, Serialize};
use serde_yaml_ng::Value;
use thiserror::Error;
use yaml_edit::{Mapping, YamlFile};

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
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: VERSION,
            input: Input::default(),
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
    #[error("could not update input.candidate_count without rewriting other YAML content")]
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
        let mut settings = source
            .as_deref()
            .map_or_else(|| Ok(Settings::default()), Settings::parse)?;
        let current = settings.input.candidate_count;
        if expected.is_some_and(|expected| expected != current) {
            return Err(Error::Conflict(current));
        }
        if source.is_some() && count == current {
            return Ok(settings);
        }

        settings.input.candidate_count = count;
        let updated = match source {
            Some(source) => edit_yaml(&source, settings)?,
            None => settings.to_yaml()?,
        };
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
        pending
            .persist(&self.path)
            .map_err(|error| self.io_error(error.error))?;
        Ok(settings)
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

fn edit_yaml(source: &str, settings: Settings) -> Result<String, Error> {
    let count = settings.input.candidate_count;
    let yaml: YamlFile = source.parse().map_err(|_| Error::Edit)?;
    let mut expected: Value = serde_yaml_ng::from_str(source)?;
    let updated = if let Some(root) = yaml.document().and_then(|doc| doc.as_mapping()) {
        let input = match root.get("input") {
            Some(node) => node.as_mapping().cloned().ok_or(Error::Edit)?,
            None => {
                let input = Mapping::new();
                input.set("candidate_count", count as i64);
                root.set("input", input);
                root.get_mapping("input").ok_or(Error::Edit)?
            }
        };
        input.set("candidate_count", count as i64);
        expected["input"]["candidate_count"] = serde_yaml_ng::to_value(count)?;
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
