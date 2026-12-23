use std::fs;
use std::io;
use std::path::Path;

use axrime_core::{AuxiliaryCodes, Engine, EnglishDictionary, TableDictionary, ZhuyinTones};

use crate::SettingsStore;

impl SettingsStore {
    /// Load optional input scheme data beside this settings file.
    /// Call when constructing the shared engine, outside the key event path.
    pub fn attach_input_dictionaries(&self, mut engine: Engine) -> Engine {
        let Some(directory) = self.path().parent() else {
            return engine;
        };
        let english = directory.join("english.dict.yaml");
        if english.is_file() {
            match EnglishDictionary::load(&english) {
                Ok(dictionary) => engine = engine.with_english_dictionary(dictionary),
                Err(error) => eprintln!("AxRime: {}: {error}", english.display()),
            }
        }
        if let Some(wubi) = load_optional(directory, "wubi.dict.yaml", TableDictionary::parse) {
            engine = engine.with_wubi(wubi);
        }
        if let Some(auxiliary) =
            load_optional(directory, "direct-aux.dict.yaml", TableDictionary::parse)
        {
            engine = engine.with_direct_auxiliary_codes(AuxiliaryCodes::new(&auxiliary));
        } else if let Some(auxiliary) =
            load_optional(directory, "aux.dict.yaml", TableDictionary::parse)
        {
            engine = engine.with_auxiliary_codes(AuxiliaryCodes::new(&auxiliary));
        }
        if let Some(tones) = load_optional(directory, "zhuyin-tones.tsv", ZhuyinTones::parse) {
            engine = engine.with_zhuyin_tones(tones);
        }
        engine
    }
}

fn load_optional<T, E: std::fmt::Display>(
    directory: &Path,
    name: &str,
    parse: impl FnOnce(&str) -> Result<T, E>,
) -> Option<T> {
    let path = directory.join(name);
    match fs::read_to_string(&path) {
        Ok(source) => match parse(&source) {
            Ok(value) => Some(value),
            Err(error) => {
                eprintln!("AxRime: {}: {error}", path.display());
                None
            }
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => {
            eprintln!("AxRime: {}: {error}", path.display());
            None
        }
    }
}
