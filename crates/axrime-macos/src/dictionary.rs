use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, RwLock, RwLockReadGuard};
use std::thread;
use std::time::{Duration, SystemTime};

use axrime_config::{DEFAULT_CANDIDATE_COUNT, SettingsStore};
use axrime_core::{Engine, EnglishDictionary, GermanDictionary, PinyinDictionary};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum InputMode {
    Pinyin,
    German,
}

#[derive(PartialEq, Eq)]
struct FileRevision {
    device: u64,
    inode: u64,
    modified: Option<SystemTime>,
    len: u64,
}

impl FileRevision {
    fn read(path: &Path) -> io::Result<Option<Self>> {
        match fs::metadata(path) {
            Ok(metadata) => Ok(Some(Self {
                device: metadata.dev(),
                inode: metadata.ino(),
                modified: metadata.modified().ok(),
                len: metadata.len(),
            })),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }
}

pub(crate) struct DictionaryEngine {
    current: Arc<RwLock<Engine>>,
    redeploy: SyncSender<()>,
}

impl DictionaryEngine {
    pub(crate) fn new(store: Option<&SettingsStore>, mode: InputMode) -> Result<Self, String> {
        let paths = match (store, mode) {
            (Some(store), InputMode::Pinyin) => {
                if let Err(error) = store.migrate_pinyin_dictionary() {
                    eprintln!("AxRime: could not migrate pinyin dictionary: {error}");
                }
                vec![
                    store.compiled_pinyin_dictionary_path(),
                    store.pinyin_dictionary_path(),
                ]
            }
            (Some(store), InputMode::German) => {
                vec![store.path().with_file_name("german.dict.yaml")]
            }
            (None, _) => Vec::new(),
        };
        let selected = read_revision(&paths).unwrap_or_else(|error| {
            eprintln!("AxRime: could not locate dictionary: {error}");
            None
        });
        let store = store.map(|store| SettingsStore::new(store.path().to_path_buf()));
        let bundled = bundled_directory();
        let current = Arc::new(RwLock::new(load_engine(
            selected_path(&selected),
            store.as_ref(),
            bundled.as_deref(),
            mode,
        )?));
        let (redeploy, requests) = mpsc::sync_channel(1);
        let engine = Arc::clone(&current);
        if let Err(error) = thread::Builder::new()
            .name("axrime-dictionary".into())
            .spawn(move || {
                watch_dictionary(
                    &paths,
                    store.as_ref(),
                    bundled.as_deref(),
                    engine,
                    selected,
                    requests,
                    mode,
                )
            })
        {
            eprintln!("AxRime: could not start the dictionary loader: {error}");
        }
        Ok(Self { current, redeploy })
    }

    pub(crate) fn current(&self) -> RwLockReadGuard<'_, Engine> {
        self.current
            .read()
            .unwrap_or_else(|error| error.into_inner())
    }

    pub(crate) fn redeploy(&self) {
        // A pending request will already reload the current file.
        let _ = self.redeploy.try_send(());
    }
}

fn watch_dictionary(
    paths: &[PathBuf],
    store: Option<&SettingsStore>,
    bundled: Option<&Path>,
    current: Arc<RwLock<Engine>>,
    mut revision: Option<(PathBuf, FileRevision)>,
    requests: Receiver<()>,
    mode: InputMode,
) {
    loop {
        let forced = match requests.recv_timeout(Duration::from_millis(250)) {
            Ok(()) => true,
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let Ok(observed) = read_revision(paths) else {
            continue;
        };
        if !forced && observed == revision {
            continue;
        }
        // A large dictionary builds its index on this thread while input continues.
        match load_engine(selected_path(&observed), store, bundled, mode) {
            Ok(engine) if read_revision(paths).is_ok_and(|latest| latest == observed) => {
                let previous = std::mem::replace(
                    &mut *current.write().unwrap_or_else(|error| error.into_inner()),
                    engine,
                );
                revision = observed;
                drop(previous);
            }
            Ok(_) => {}
            Err(error) => eprintln!("AxRime: {error}"),
        }
    }
}

fn read_revision(paths: &[PathBuf]) -> io::Result<Option<(PathBuf, FileRevision)>> {
    for path in paths {
        if let Some(revision) = FileRevision::read(path)? {
            return Ok(Some((path.clone(), revision)));
        }
    }
    Ok(None)
}

fn selected_path(revision: &Option<(PathBuf, FileRevision)>) -> Option<&Path> {
    revision.as_ref().map(|(path, _)| path.as_path())
}

fn bundled_directory() -> Option<PathBuf> {
    let executable = std::env::current_exe().ok()?;
    let macos = executable.parent()?;
    let contents = macos.parent()?;
    if macos.file_name()? != "MacOS" || contents.file_name()? != "Contents" {
        return None;
    }
    Some(contents.join("Resources").join("dictionaries"))
}

fn load_engine(
    path: Option<&Path>,
    store: Option<&SettingsStore>,
    bundled: Option<&Path>,
    mode: InputMode,
) -> Result<Engine, String> {
    if mode == InputMode::German {
        let bundled = bundled.map(|dir| dir.join("german.dict.yaml"));
        for path in path.into_iter().chain(bundled.as_deref()) {
            match fs::read_to_string(path) {
                Ok(yaml) => match GermanDictionary::parse(&yaml) {
                    Ok(dictionary) => {
                        return Engine::new_german(dictionary, DEFAULT_CANDIDATE_COUNT)
                            .map_err(|error| error.to_string());
                    }
                    Err(error) => eprintln!("AxRime: {}: {error}", path.display()),
                },
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => eprintln!("AxRime: {}: {error}", path.display()),
            }
        }
        let dictionary = GermanDictionary::parse(include_str!("../data/german.dict.yaml"))
            .map_err(|error| error.to_string())?;
        return Engine::new_german(dictionary, DEFAULT_CANDIDATE_COUNT)
            .map_err(|error| error.to_string());
    }
    let bundled_pinyin = bundled.map(|directory| directory.join("pinyin.axdict"));
    let dictionary = load_dictionary(path, bundled_pinyin.as_deref())?;
    let mut engine = Engine::new_pinyin(dictionary, DEFAULT_CANDIDATE_COUNT)
        .map(Engine::with_mixed_input)
        .map_err(|error| error.to_string())?;
    if let Some(path) = bundled.map(|directory| directory.join("english.dict.yaml")) {
        match EnglishDictionary::load(&path) {
            Ok(dictionary) => engine = engine.with_english_dictionary(dictionary),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => eprintln!("AxRime: {}: {error}", path.display()),
        }
    }
    Ok(match store {
        Some(store) => store.attach_input_dictionaries(engine),
        None => engine,
    })
}

fn load_dictionary(
    selected: Option<&Path>,
    bundled: Option<&Path>,
) -> Result<PinyinDictionary, String> {
    for path in selected.into_iter().chain(bundled) {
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
    PinyinDictionary::bundled().map_err(|error| error.to_string())
}
