use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::{Arc, RwLock, RwLockReadGuard};
use std::thread;
use std::time::{Duration, SystemTime};

use axrime_config::DEFAULT_CANDIDATE_COUNT;
use axrime_core::{Engine, PinyinDictionary};

#[derive(PartialEq, Eq)]
pub(crate) struct FileRevision {
    device: u64,
    inode: u64,
    modified: Option<SystemTime>,
    len: u64,
}

impl FileRevision {
    pub(crate) fn read(path: &Path) -> io::Result<Option<Self>> {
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
    pub(crate) fn new(path: Option<PathBuf>) -> Result<Self, String> {
        let revision = read_revision(path.as_deref()).unwrap_or_default();
        let current = Arc::new(RwLock::new(load_engine(path.as_deref())?));
        let (redeploy, requests) = mpsc::sync_channel(1);
        let engine = Arc::clone(&current);
        if let Err(error) = thread::Builder::new()
            .name("axrime-dictionary".into())
            .spawn(move || watch_dictionary(path.as_deref(), engine, revision, requests))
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
    path: Option<&Path>,
    current: Arc<RwLock<Engine>>,
    mut revision: Option<FileRevision>,
    requests: Receiver<()>,
) {
    loop {
        let forced = match requests.recv_timeout(Duration::from_millis(250)) {
            Ok(()) => true,
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let Ok(observed) = read_revision(path) else {
            continue;
        };
        if !forced && observed == revision {
            continue;
        }
        // A large dictionary builds its index on this thread while input continues.
        match load_engine(path) {
            Ok(engine) if read_revision(path).is_ok_and(|latest| latest == observed) => {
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

fn read_revision(path: Option<&Path>) -> io::Result<Option<FileRevision>> {
    path.map_or(Ok(None), FileRevision::read)
}

fn load_engine(path: Option<&Path>) -> Result<Engine, String> {
    let dictionary = load_dictionary(path)?;
    Engine::new_pinyin(dictionary, DEFAULT_CANDIDATE_COUNT)
        .map(Engine::with_mixed_input)
        .map_err(|error| error.to_string())
}

fn load_dictionary(path: Option<&Path>) -> Result<PinyinDictionary, String> {
    if let Some(path) = path {
        match fs::read_to_string(path) {
            Ok(source) => match PinyinDictionary::parse(&source) {
                Ok(dictionary) if !dictionary.is_empty() => return Ok(dictionary),
                Ok(_) => eprintln!("AxRime: {}: dictionary has no entries", path.display()),
                Err(error) => eprintln!("AxRime: {}: {error}", path.display()),
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => eprintln!("AxRime: {}: {error}", path.display()),
        }
    }
    PinyinDictionary::bundled().map_err(|error| error.to_string())
}
