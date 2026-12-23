use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use axrime_core::PersonalDictionary;
use serde::{Deserialize, Serialize};

use super::{Error, SettingsStore};

const VERSION: u32 = 1;

#[derive(Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum PersonalSyncRevision {
    Synced(String),
    Legacy(PersonalDictionary),
}

#[derive(Debug, Serialize)]
pub struct PersonalSyncPreview {
    pub revision: PersonalSyncRevision,
    pub added: PersonalDictionary,
    pub removed: PersonalDictionary,
}

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum PersonalFile {
    Synced(Profile),
    Legacy(PersonalDictionary),
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    replica: String,
    revision: u64,
    archive: Archive,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Archive {
    version: u32,
    words: BTreeMap<String, BTreeMap<String, WordHistory>>,
}

#[derive(Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
struct WordHistory {
    // Highest operation observed from each replica for this word.
    seen: BTreeMap<String, u64>,
    // Writes that have not been superseded by another write to this word.
    writes: BTreeMap<String, Write>,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
struct Write {
    counter: u64,
    present: bool,
}

impl SettingsStore {
    pub fn personal_dictionary(&self) -> Result<PersonalDictionary, Error> {
        let store = Self::new(self.personal_dictionary_path());
        store.read_personal()?.dictionary()
    }

    pub fn update_personal_dictionary(
        &self,
        dictionary: PersonalDictionary,
        expected: &PersonalDictionary,
    ) -> Result<PersonalDictionary, Error> {
        let dictionary = dictionary.validate()?;
        let store = Self::new(self.personal_dictionary_path());
        let (parent, _lock) = store.write_lock()?;
        let mut file = store.read_personal()?;
        let current = file.dictionary()?;
        if &current != expected {
            return Err(Error::PersonalDictionaryConflict);
        }
        store.replace_personal(parent, &mut file, &current, &dictionary)?;
        Ok(dictionary)
    }

    /// Merge a newly composed phrase into the editable personal dictionary.
    pub fn record_personal_phrase(&self, text: &str, code: &str) -> Result<(), Error> {
        let (_, _settings_lock) = self.write_lock()?;
        if !self.read()?.input.learn_from_selection {
            return Ok(());
        }
        let store = Self::new(self.personal_dictionary_path());
        let (parent, _lock) = store.write_lock()?;
        let mut file = store.read_personal()?;
        let current = file.dictionary()?;
        let mut dictionary = current.clone();
        if dictionary.insert(text, code)? {
            store.replace_personal(parent, &mut file, &current, &dictionary)?;
        }
        Ok(())
    }

    /// Remove a candidate's exact text and code from both user stores.
    pub fn remove_user_candidate(&self, text: &str, code: &str) -> Result<bool, Error> {
        let (_, _settings_lock) = self.write_lock()?;
        let store = Self::new(self.personal_dictionary_path());
        let (parent, _lock) = store.write_lock()?;
        let mut file = store.read_personal()?;
        let current = file.dictionary()?;
        let mut dictionary = current.clone();
        let personal_removed = dictionary.remove(text, code);
        // Write frequencies first so a failed personal write leaves the word available to retry.
        let learning_removed = self.remove_learned_candidate(text, code)?;
        if personal_removed {
            store.replace_personal(parent, &mut file, &current, &dictionary)?;
        }
        Ok(personal_removed || learning_removed)
    }

    /// Export the saved dictionary and its deletion history, initializing sync if needed.
    pub fn export_personal_sync(&self) -> Result<String, Error> {
        let store = Self::new(self.personal_dictionary_path());
        let (parent, _lock) = store.write_lock()?;
        let file = store.read_personal()?;
        let initialize = matches!(file, PersonalFile::Legacy(_));
        let profile = store.sync_profile(file)?;
        let archive = serde_yaml_ng::to_string(&profile.archive)?;
        if initialize {
            store.write_sync_profile(parent, &profile)?;
        }
        Ok(archive)
    }

    pub fn preview_personal_sync(&self, source: &str) -> Result<PersonalSyncPreview, Error> {
        let remote = Archive::parse(source)?;
        let store = Self::new(self.personal_dictionary_path());
        let file = store.read_personal()?;
        let current = file.dictionary()?;
        let revision = file.revision();
        let mut profile = store.sync_profile(file)?;
        profile.archive.merge(remote)?;
        let merged = profile.archive.dictionary()?;
        Ok(PersonalSyncPreview {
            revision,
            added: difference(&merged, &current)?,
            removed: difference(&current, &merged)?,
        })
    }

    pub fn apply_personal_sync(
        &self,
        source: &str,
        expected: &PersonalSyncRevision,
    ) -> Result<PersonalDictionary, Error> {
        let remote = Archive::parse(source)?;
        let store = Self::new(self.personal_dictionary_path());
        let (parent, _lock) = store.write_lock()?;
        let file = store.read_personal()?;
        if &file.revision() != expected {
            return Err(Error::PersonalDictionaryConflict);
        }
        let mut profile = store.sync_profile(file)?;
        let changed = profile.archive.merge(remote)?;
        let dictionary = profile.archive.dictionary()?;
        if changed {
            profile.advance()?;
            store.write_sync_profile(parent, &profile)?;
        }
        Ok(dictionary)
    }

    fn read_personal(&self) -> Result<PersonalFile, Error> {
        let Some(source) = self.read_source()? else {
            return Ok(PersonalFile::Legacy(PersonalDictionary::default()));
        };
        let file = serde_yaml_ng::from_str(&source).map_err(Error::PersonalSyncYaml)?;
        match file {
            PersonalFile::Legacy(dictionary) => Ok(PersonalFile::Legacy(dictionary.validate()?)),
            PersonalFile::Synced(profile) => {
                if !valid_replica(&profile.replica) {
                    return Err(Error::PersonalSyncHistory);
                }
                profile.archive.validate()?;
                Ok(PersonalFile::Synced(profile))
            }
        }
    }

    fn sync_profile(&self, file: PersonalFile) -> Result<Profile, Error> {
        match file {
            PersonalFile::Synced(profile) => Ok(profile),
            PersonalFile::Legacy(dictionary) => {
                let replica = self.new_sync_replica()?;
                let mut archive = Archive {
                    version: VERSION,
                    words: BTreeMap::new(),
                };
                for (text, code) in dictionary.iter() {
                    archive.write(text, code, &replica, true)?;
                }
                Ok(Profile {
                    replica,
                    revision: 0,
                    archive,
                })
            }
        }
    }

    fn replace_personal(
        &self,
        parent: &Path,
        file: &mut PersonalFile,
        current: &PersonalDictionary,
        updated: &PersonalDictionary,
    ) -> Result<(), Error> {
        if current == updated {
            return Ok(());
        }
        match file {
            PersonalFile::Legacy(_) => self.replace_source(parent, &updated.to_yaml()?),
            PersonalFile::Synced(profile) => {
                for (before, after, present) in
                    [(current, updated, true), (updated, current, false)]
                {
                    let before: BTreeSet<_> = before.iter().collect();
                    for (text, code) in after.iter().filter(|key| !before.contains(key)) {
                        profile
                            .archive
                            .write(text, code, &profile.replica, present)?;
                    }
                }
                profile.advance()?;
                self.write_sync_profile(parent, profile)
            }
        }
    }

    fn write_sync_profile(&self, parent: &Path, profile: &Profile) -> Result<(), Error> {
        self.replace_source(parent, &serde_yaml_ng::to_string(profile)?)
    }
}

impl PersonalFile {
    fn dictionary(&self) -> Result<PersonalDictionary, Error> {
        match self {
            Self::Legacy(dictionary) => Ok(dictionary.clone()),
            Self::Synced(profile) => profile.archive.dictionary(),
        }
    }

    fn revision(&self) -> PersonalSyncRevision {
        match self {
            Self::Legacy(dictionary) => PersonalSyncRevision::Legacy(dictionary.clone()),
            Self::Synced(profile) => {
                PersonalSyncRevision::Synced(format!("{}:{}", profile.replica, profile.revision))
            }
        }
    }
}

impl Profile {
    fn advance(&mut self) -> Result<(), Error> {
        self.revision = self
            .revision
            .checked_add(1)
            .ok_or(Error::PersonalSyncHistory)?;
        Ok(())
    }
}

impl Archive {
    fn parse(source: &str) -> Result<Self, Error> {
        let archive: Self = serde_yaml_ng::from_str(source).map_err(Error::PersonalSyncYaml)?;
        archive.validate()?;
        Ok(archive)
    }

    fn validate(&self) -> Result<(), Error> {
        if self.version != VERSION {
            return Err(Error::PersonalSyncVersion(self.version));
        }
        let mut keys = PersonalDictionary::default();
        for (text, spellings) in &self.words {
            if spellings.is_empty() {
                return Err(Error::PersonalSyncHistory);
            }
            for (code, history) in spellings {
                keys.insert(text, code)?;
                if history.writes.is_empty()
                    || !history
                        .seen
                        .iter()
                        .all(|(replica, counter)| valid_replica(replica) && *counter > 0)
                    || !history
                        .writes
                        .iter()
                        .all(|(replica, write)| history.seen.get(replica) == Some(&write.counter))
                {
                    return Err(Error::PersonalSyncHistory);
                }
            }
        }
        Ok(())
    }

    fn dictionary(&self) -> Result<PersonalDictionary, Error> {
        let mut dictionary = PersonalDictionary::default();
        for (text, spellings) in &self.words {
            for (code, history) in spellings {
                // A deletion wins over an addition that was made without seeing it.
                if history.writes.values().all(|write| write.present) {
                    dictionary.insert(text, code)?;
                }
            }
        }
        Ok(dictionary)
    }

    fn write(&mut self, text: &str, code: &str, replica: &str, present: bool) -> Result<(), Error> {
        let history = self
            .words
            .entry(text.into())
            .or_default()
            .entry(code.into())
            .or_insert_with(|| WordHistory {
                seen: BTreeMap::new(),
                writes: BTreeMap::new(),
            });
        let counter = history.seen.entry(replica.into()).or_default();
        *counter = counter.checked_add(1).ok_or(Error::PersonalSyncHistory)?;
        history.writes.clear();
        history.writes.insert(
            replica.into(),
            Write {
                counter: *counter,
                present,
            },
        );
        Ok(())
    }

    fn merge(&mut self, remote: Self) -> Result<bool, Error> {
        use std::collections::btree_map::Entry;

        let mut changed = false;
        for (text, spellings) in remote.words {
            let local = self.words.entry(text).or_default();
            for (code, history) in spellings {
                match local.entry(code) {
                    Entry::Vacant(entry) => {
                        entry.insert(history);
                        changed = true;
                    }
                    Entry::Occupied(mut entry) => {
                        let merged = entry.get().merge(&history)?;
                        if &merged != entry.get() {
                            entry.insert(merged);
                            changed = true;
                        }
                    }
                }
            }
        }
        Ok(changed)
    }
}

impl WordHistory {
    fn merge(&self, remote: &Self) -> Result<Self, Error> {
        let mut seen = self.seen.clone();
        for (replica, counter) in &remote.seen {
            let local = seen.entry(replica.clone()).or_default();
            *local = (*local).max(*counter);
        }
        let mut writes = BTreeMap::new();
        for (state, other) in [(self, remote), (remote, self)] {
            for (replica, write) in &state.writes {
                if let Some(peer) = other
                    .writes
                    .get(replica)
                    .filter(|peer| peer.counter == write.counter)
                {
                    if peer != write {
                        return Err(Error::PersonalSyncHistory);
                    }
                    writes.insert(replica.clone(), *write);
                } else if other
                    .seen
                    .get(replica)
                    .is_none_or(|counter| *counter < write.counter)
                {
                    writes.insert(replica.clone(), *write);
                }
            }
        }
        if writes.is_empty() {
            return Err(Error::PersonalSyncHistory);
        }
        Ok(Self { seen, writes })
    }
}

fn difference(
    first: &PersonalDictionary,
    second: &PersonalDictionary,
) -> Result<PersonalDictionary, Error> {
    let second: BTreeSet<_> = second.iter().collect();
    let mut result = PersonalDictionary::default();
    for (text, code) in first.iter().filter(|key| !second.contains(key)) {
        result.insert(text, code)?;
    }
    Ok(result)
}

pub(crate) fn valid_replica(replica: &str) -> bool {
    replica.len() == 32
        && replica
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

impl SettingsStore {
    pub(crate) fn new_sync_replica(&self) -> Result<String, Error> {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes)
            .map_err(|error| self.io_error(io::Error::other(error.to_string())))?;
        Ok(format!("{:032x}", u128::from_be_bytes(bytes)))
    }
}
