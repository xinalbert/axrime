use std::fs;
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use axrime_core::{PinyinDictionary, Session};

use crate::{Error, LearningCache, SettingsStore};

/// User dictionaries shared by a frontend's Pinyin sessions for one profile.
pub struct UserDictionaries {
    store: SettingsStore,
    learning: LearningCache,
    personal: Option<Arc<PinyinDictionary>>,
    personal_revision: Option<Revision>,
}

impl UserDictionaries {
    pub fn new(store: SettingsStore) -> Self {
        Self {
            store,
            learning: LearningCache::default(),
            personal: None,
            personal_revision: None,
        }
    }

    pub fn settings_path(&self) -> &Path {
        self.store.path()
    }

    pub fn prepare(&mut self, session: &mut Session, learn: bool) {
        let (personal, frequencies) = self.snapshots(learn && !session.is_sensitive());
        session.set_personal_dictionary(personal);
        session.set_learning(frequencies);
    }

    /// Call after the frontend has handed the composition's text to its client.
    pub fn finish_selection(&self, session: &mut Session, sensitive: bool) -> Result<(), Error> {
        let candidates = session.take_selected_candidates();
        let phrase = session.take_personal_phrase();
        session.set_learning(None);
        if sensitive || session.is_sensitive() {
            return Ok(());
        }
        let personal = phrase.map_or(Ok(()), |(text, code)| {
            self.store.record_personal_phrase(&text, &code)
        });
        let frequencies = self.store.record_selections(&candidates);
        personal.and(frequencies)
    }

    pub fn delete_candidate(&mut self, session: &mut Session, learn: bool) -> Result<bool, Error> {
        let Some(candidate) = session.selected_dictionary_candidate() else {
            return Ok(false);
        };
        let removed = self
            .store
            .remove_user_candidate(&candidate.text, &candidate.code)?;
        if removed {
            let (personal, frequencies) = self.snapshots(learn);
            session.refresh_user_candidates(personal, frequencies);
        }
        Ok(removed)
    }

    fn snapshots(
        &mut self,
        learn: bool,
    ) -> (
        Option<Arc<PinyinDictionary>>,
        Option<Arc<axrime_core::LearnedFrequencies>>,
    ) {
        let path = self.store.personal_dictionary_path();
        match Revision::read(&path) {
            Ok(revision) if revision != self.personal_revision => {
                self.personal_revision = revision;
                match self.store.personal_dictionary() {
                    Ok(dictionary) => {
                        self.personal = PinyinDictionary::from_personal(&dictionary).map(Arc::new);
                    }
                    Err(error) => eprintln!("AxRime: {error}"),
                }
            }
            Ok(_) => {}
            Err(error) => eprintln!("AxRime: {}: {error}", path.display()),
        }
        let frequencies = learn.then(|| self.learning.snapshot(&self.store).unwrap_or_default());
        (self.personal.clone(), frequencies)
    }
}

#[derive(PartialEq, Eq)]
struct Revision {
    #[cfg(unix)]
    device: u64,
    #[cfg(unix)]
    inode: u64,
    modified: Option<SystemTime>,
    len: u64,
}

impl Revision {
    fn read(path: &Path) -> io::Result<Option<Self>> {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;

        match fs::metadata(path) {
            Ok(metadata) if metadata.is_file() => Ok(Some(Self {
                #[cfg(unix)]
                device: metadata.dev(),
                #[cfg(unix)]
                inode: metadata.ino(),
                modified: metadata.modified().ok(),
                len: metadata.len(),
            })),
            Ok(_) => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected a regular file",
            )),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }
}
