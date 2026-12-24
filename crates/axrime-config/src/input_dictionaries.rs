use std::fs;
use std::io;
use std::path::Path;

use axrime_core::{
    AuxiliaryCodes, DictionaryError, Engine, EnglishDictionary, PinyinDictionary, TableDictionary,
    ZhuyinTones,
};

use crate::SettingsStore;

/// Load the profile dictionary first, then the installed data, then the development vocabulary.
pub fn load_pinyin_dictionary(
    profile: Option<&Path>,
    bundled: Option<&Path>,
) -> Result<PinyinDictionary, DictionaryError> {
    let bundled = bundled.map(|directory| directory.join("pinyin.axdict"));
    for path in profile.into_iter().chain(bundled.as_deref()) {
        let loaded = if path.extension().is_some_and(|ext| ext == "axdict") {
            PinyinDictionary::load_managed_compiled(path)
        } else {
            PinyinDictionary::load_cached(path)
        };
        match loaded {
            Ok(dictionary) if !dictionary.is_empty() => return Ok(dictionary),
            Ok(_) => eprintln!("AxRime: {}: dictionary has no entries", path.display()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => eprintln!("AxRime: {}: {error}", path.display()),
        }
    }
    PinyinDictionary::bundled()
}

/// Attach the installed English data before applying any profile overrides.
pub fn attach_bundled_english(engine: Engine, directory: Option<&Path>) -> Engine {
    let Some(directory) = directory else {
        return engine;
    };
    let path = directory.join("english.dict.yaml");
    match EnglishDictionary::load(&path) {
        Ok(dictionary) => engine.with_english_dictionary(dictionary),
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                eprintln!("AxRime: {}: {error}", path.display());
            }
            engine
        }
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use axrime_core::{KeyEvent, KeyOutcome};

    #[test]
    fn desktop_dictionary_loads_installed_tables_and_prefers_profile_overrides() {
        let directory = tempfile::tempdir().unwrap();
        let bundled = directory.path().join("dictionaries");
        fs::create_dir_all(bundled.join("en_dicts")).unwrap();
        PinyinDictionary::compile_yaml(
            &bundled.join("pinyin.axdict"),
            "name: bundled\nversion: 1\n...\n甲\tjia\t1\n",
        )
        .unwrap();
        fs::write(
            bundled.join("english.dict.yaml"),
            "name: english\nversion: 1\nimport_tables: [en_dicts/en]\n...\n",
        )
        .unwrap();
        fs::write(
            bundled.join("en_dicts/en.dict.yaml"),
            "name: en\nversion: 1\n...\nPlaywright\tplaywright\t1\n",
        )
        .unwrap();
        let profile = directory.path().join("profile.dict.yaml");
        let installed = load_pinyin_dictionary(Some(&profile), Some(&bundled)).unwrap();
        let engine =
            attach_bundled_english(Engine::new_pinyin(installed, 5).unwrap(), Some(&bundled));
        assert_commit(&engine, "jia", "甲");
        assert_commit(&engine, "playwright", "Playwright");

        fs::write(&profile, "name: profile\nversion: 1\n...\n加\tjia\t1\n").unwrap();
        fs::write(
            directory.path().join("english.dict.yaml"),
            "name: profile_english\nversion: 1\n...\nProfile\tplaywright\t1\n",
        )
        .unwrap();
        let installed = load_pinyin_dictionary(Some(&profile), Some(&bundled)).unwrap();
        let engine =
            attach_bundled_english(Engine::new_pinyin(installed, 5).unwrap(), Some(&bundled));
        let engine = SettingsStore::new(directory.path().join("config.yaml"))
            .attach_input_dictionaries(engine);
        assert_commit(&engine, "jia", "加");
        assert_commit(&engine, "playwright", "Profile");
    }

    fn assert_commit(engine: &Engine, keys: &str, expected: &str) {
        let mut session = engine.new_session();
        for key in keys.chars() {
            assert_eq!(
                session.process_key(KeyEvent::Char(key)),
                KeyOutcome::Handled
            );
        }
        assert_eq!(
            session.process_key(KeyEvent::SelectCandidate(0)),
            KeyOutcome::Commit(expected.into()),
        );
    }
}
