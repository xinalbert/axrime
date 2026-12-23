use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use axrime_core::{PinyinDictionary, PinyinImportReport};

use crate::{Error, SettingsStore};

impl SettingsStore {
    /// The YAML source used by profiles created before compiled dictionaries.
    pub fn pinyin_dictionary_path(&self) -> PathBuf {
        self.path_with_suffix(".pinyin.dict.yaml")
    }

    pub fn compiled_pinyin_dictionary_path(&self) -> PathBuf {
        self.path_with_suffix(".pinyin.axdict")
    }

    pub fn import_pinyin_dictionary(&self, yaml: &str) -> Result<(), Error> {
        let (_parent, _lock) = self.write_lock()?;
        let path = self.compiled_pinyin_dictionary_path();
        PinyinDictionary::compile_yaml(&path, yaml).map_err(|source| Error::Io { path, source })
    }

    pub fn import_pinyin_tables(
        &self,
        files: &[(&str, &str)],
    ) -> Result<PinyinImportReport, Error> {
        let (_parent, _lock) = self.write_lock()?;
        let path = self.compiled_pinyin_dictionary_path();
        PinyinDictionary::compile_tables(&path, files).map_err(|source| Error::Io { path, source })
    }

    /// Upgrade a legacy selection once, retaining its YAML for older clients.
    pub fn migrate_pinyin_dictionary(&self) -> Result<(), Error> {
        let path = self.compiled_pinyin_dictionary_path();
        let legacy = self.pinyin_dictionary_path();
        if exists(&path)? || !exists(&legacy)? {
            return Ok(());
        }
        let (_parent, _lock) = self.write_lock()?;
        if exists(&path)? || !exists(&legacy)? {
            return Ok(());
        }
        let yaml = fs::read_to_string(&legacy).map_err(|source| Error::Io {
            path: legacy,
            source,
        })?;
        PinyinDictionary::compile_yaml(&path, &yaml).map_err(|source| Error::Io { path, source })
    }

    pub fn reset_pinyin_dictionary(&self) -> Result<(), Error> {
        let (_parent, _lock) = self.write_lock()?;
        let legacy = self.pinyin_dictionary_path();
        remove(&legacy)?;
        if let Err(error) = PinyinDictionary::discard_cached_index(&legacy) {
            eprintln!(
                "AxRime: {}: could not remove pinyin index: {error}",
                legacy.display()
            );
        }
        remove(&self.compiled_pinyin_dictionary_path())
    }
}

fn exists(path: &Path) -> Result<bool, Error> {
    path.try_exists().map_err(|source| Error::Io {
        path: path.to_owned(),
        source,
    })
}

fn remove(path: &Path) -> Result<(), Error> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(Error::Io {
            path: path.to_owned(),
            source,
        }),
    }
}
