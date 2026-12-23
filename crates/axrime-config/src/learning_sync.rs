use std::cmp::Ordering;
use std::collections::BTreeMap;

use axrime_core::{LearnedEntry, LearnedFrequencies};
use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};
use serde::{Deserialize, Serialize};

use crate::learning::{
    VERSION as LOCAL_DATABASE_VERSION, advance_revision, database_version, read_counts,
};
use crate::personal_sync::valid_replica;
use crate::{Error, SettingsStore};

pub(crate) const SYNC_DATABASE_VERSION: i64 = 2;
const ARCHIVE_VERSION: u32 = 1;
const PREVIEW_REPLICA: &str = "";

#[derive(Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum LearningSyncRevision {
    Synced(String),
    Legacy(LearnedFrequencies),
}

#[derive(Debug, Serialize)]
pub struct LearningSyncPreview {
    pub revision: LearningSyncRevision,
    pub changes: Vec<LearningChange>,
}

#[derive(Debug, Serialize)]
pub struct LearningChange {
    pub text: String,
    pub code: String,
    pub before: u32,
    pub after: u32,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Archive {
    version: u32,
    counts_by_word: BTreeMap<String, BTreeMap<String, WordState>>,
}

#[derive(Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
struct WordState {
    #[serde(default, skip_serializing_if = "Epoch::is_initial")]
    epoch: Epoch,
    counts: BTreeMap<String, u32>,
}

/// An absolute edit that lowers a count starts a new epoch for that exact word.
/// Same-counter resets favor deletions, with the replica ID as a stable tiebreaker.
#[derive(Default, Deserialize, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(deny_unknown_fields)]
struct Epoch {
    number: i64,
    deleted: bool,
    replica: String,
}

impl SettingsStore {
    pub fn export_learning_sync(&self) -> Result<String, Error> {
        let mut database = self
            .open_learning_database(true)?
            .expect("creation requested");
        let transaction = database.transaction_with_behavior(TransactionBehavior::Immediate)?;
        self.enable_learning_sync(&transaction)?;
        let yaml = serde_yaml_ng::to_string(&Archive::read(&transaction)?)?;
        transaction.commit()?;
        Ok(yaml)
    }

    pub fn preview_learning_sync(&self, source: &str) -> Result<LearningSyncPreview, Error> {
        let incoming = Archive::parse(source)?;
        let path = self.learned_database_path();
        if path
            .try_exists()
            .map_err(|error| Self::new(path.clone()).io_error(error))?
        {
            // Preview may open v1 or v2 databases. An empty file from a failed
            // legacy migration is handled using the same legacy snapshot as a missing file.
            let mut database = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            let transaction = database.transaction()?;
            match database_version(&transaction)? {
                SYNC_DATABASE_VERSION => {
                    let preview =
                        Archive::read(&transaction)?.preview(incoming, revision(&transaction)?);
                    transaction.commit()?;
                    return Ok(preview);
                }
                LOCAL_DATABASE_VERSION => {
                    let local = read_counts(&transaction, None)?;
                    transaction.commit()?;
                    return Ok(preview_legacy(local, incoming));
                }
                0 => {}
                version => return Err(Error::LearningDatabaseVersion(version)),
            }
        }
        let legacy = Self::new(self.learned_frequencies_path()).read_source()?;
        let local = legacy
            .as_deref()
            .map(LearnedFrequencies::parse)
            .transpose()?
            .unwrap_or_default();
        Ok(preview_legacy(local, incoming))
    }

    pub fn apply_learning_sync(
        &self,
        source: &str,
        expected: &LearningSyncRevision,
    ) -> Result<LearnedFrequencies, Error> {
        let incoming = Archive::parse(source)?;
        let mut database = self
            .open_learning_database(true)?
            .expect("creation requested");
        let transaction = database.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if &revision(&transaction)? != expected {
            return Err(Error::LearningConflict);
        }
        self.enable_learning_sync(&transaction)?;
        let mut local = Archive::read(&transaction)?;
        let replacements = local.merge(incoming);
        if !replacements.is_empty() {
            let revision = advance_revision(&transaction, true)?;
            for LearningChange {
                text, code, after, ..
            } in replacements
            {
                let state = &local.counts_by_word[&text][&code];
                write_state(&transaction, &text, &code, state)?;
                match after {
                    0 => {
                        transaction.execute(
                            "DELETE FROM learned_entries WHERE text = ?1 AND code = ?2",
                            params![text, code],
                        )?;
                    }
                    count => {
                        transaction.execute(
                            "INSERT INTO learned_entries VALUES (?1, ?2, ?3, ?4)
                             ON CONFLICT (text, code) DO UPDATE SET
                                count = excluded.count, revision = excluded.revision",
                            params![text, code, count, revision],
                        )?;
                    }
                }
            }
        }
        let frequencies = read_counts(&transaction, None)?;
        transaction.commit()?;
        Ok(frequencies)
    }

    fn enable_learning_sync(&self, transaction: &Transaction<'_>) -> Result<(), Error> {
        if replica(transaction)?.is_some() {
            return Ok(());
        }
        let id = self.new_sync_replica()?;
        transaction.execute_batch(
            "CREATE TABLE learning_sync_device (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                replica TEXT NOT NULL
            );
            CREATE TABLE learning_sync_epochs (
                text TEXT NOT NULL,
                code TEXT NOT NULL,
                number INTEGER NOT NULL CHECK (number > 0),
                deleted INTEGER NOT NULL CHECK (deleted IN (0, 1)),
                replica TEXT NOT NULL,
                PRIMARY KEY (text, code)
            ) WITHOUT ROWID;
            CREATE TABLE learning_sync_counts (
                text TEXT NOT NULL,
                code TEXT NOT NULL,
                replica TEXT NOT NULL,
                count INTEGER NOT NULL CHECK (count BETWEEN 1 AND 4294967295),
                PRIMARY KEY (text, code, replica)
            ) WITHOUT ROWID;",
        )?;
        transaction.execute("INSERT INTO learning_sync_device VALUES (1, ?1)", [&id])?;
        transaction.execute(
            "INSERT INTO learning_sync_counts SELECT text, code, ?1, count FROM learned_entries",
            [&id],
        )?;
        transaction.pragma_update(None, "user_version", SYNC_DATABASE_VERSION)?;
        Ok(())
    }
}

pub(crate) fn replica(database: &Connection) -> Result<Option<String>, Error> {
    if database_version(database)? == SYNC_DATABASE_VERSION {
        let id = database.query_row(
            "SELECT replica FROM learning_sync_device WHERE id = 1",
            [],
            |row| row.get(0),
        )?;
        return Ok(Some(id));
    }
    Ok(None)
}

fn revision(database: &Connection) -> Result<LearningSyncRevision, Error> {
    let Some(replica) = replica(database)? else {
        return Ok(LearningSyncRevision::Legacy(read_counts(database, None)?));
    };
    let revision: i64 = database.query_row(
        "SELECT revision FROM learning_state WHERE id = 1",
        [],
        |row| row.get(0),
    )?;
    Ok(LearningSyncRevision::Synced(format!(
        "{replica}:{revision}"
    )))
}

pub(crate) fn add_count(
    transaction: &Transaction<'_>,
    text: &str,
    code: &str,
    replica: &str,
    count: u32,
) -> Result<(), Error> {
    transaction
        .prepare_cached(
            "INSERT INTO learning_sync_counts VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (text, code, replica) DO UPDATE SET
            count = min(learning_sync_counts.count + excluded.count, 4294967295)",
        )?
        .execute(params![text, code, replica, count])?;
    Ok(())
}

pub(crate) fn reset(
    transaction: &Transaction<'_>,
    text: &str,
    code: &str,
    replica: &str,
    count: u32,
) -> Result<(), Error> {
    let current: Option<i64> = transaction
        .query_row(
            "SELECT number FROM learning_sync_epochs WHERE text = ?1 AND code = ?2",
            params![text, code],
            |row| row.get(0),
        )
        .optional()?;
    let number = current
        .unwrap_or(0)
        .checked_add(1)
        .ok_or(Error::LearningSyncHistory)?;
    let mut state = WordState {
        epoch: Epoch {
            number,
            deleted: count == 0,
            replica: replica.into(),
        },
        counts: BTreeMap::new(),
    };
    if count > 0 {
        state.counts.insert(replica.into(), count);
    }
    write_state(transaction, text, code, &state)
}

pub(crate) fn record_edit(
    transaction: &Transaction<'_>,
    replica: &str,
    before: &LearnedFrequencies,
    after: &LearnedFrequencies,
) -> Result<(), Error> {
    for entry in before.entries() {
        let new = after.count(&entry.text, &entry.code);
        if new < entry.count {
            reset(transaction, &entry.text, &entry.code, replica, new)?;
        }
    }
    for entry in after.entries() {
        let previous = before.count(&entry.text, &entry.code);
        if entry.count > previous {
            add_count(
                transaction,
                &entry.text,
                &entry.code,
                replica,
                entry.count - previous,
            )?;
        }
    }
    Ok(())
}

fn write_state(
    transaction: &Transaction<'_>,
    text: &str,
    code: &str,
    state: &WordState,
) -> Result<(), Error> {
    if !state.epoch.is_initial() {
        transaction
            .prepare_cached(
                "INSERT INTO learning_sync_epochs VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (text, code) DO UPDATE SET
                number = excluded.number, deleted = excluded.deleted, replica = excluded.replica",
            )?
            .execute(params![
                text,
                code,
                state.epoch.number,
                state.epoch.deleted,
                state.epoch.replica
            ])?;
    }
    transaction
        .prepare_cached("DELETE FROM learning_sync_counts WHERE text = ?1 AND code = ?2")?
        .execute(params![text, code])?;
    for (replica, count) in &state.counts {
        add_count(transaction, text, code, replica, *count)?;
    }
    Ok(())
}

fn preview_legacy(local: LearnedFrequencies, incoming: Archive) -> LearningSyncPreview {
    let mut archive = Archive::empty();
    for entry in local.entries() {
        archive
            .word(&entry.text, &entry.code)
            .counts
            .insert(PREVIEW_REPLICA.into(), entry.count);
    }
    archive.preview(incoming, LearningSyncRevision::Legacy(local))
}

impl Archive {
    fn empty() -> Self {
        Self {
            version: ARCHIVE_VERSION,
            counts_by_word: BTreeMap::new(),
        }
    }

    fn parse(source: &str) -> Result<Self, Error> {
        let archive: Self = serde_yaml_ng::from_str(source).map_err(Error::LearningSyncYaml)?;
        if archive.version != ARCHIVE_VERSION {
            return Err(Error::LearningSyncVersion(archive.version));
        }
        let mut keys = Vec::new();
        for (text, spellings) in &archive.counts_by_word {
            if spellings.is_empty() {
                return Err(Error::LearningSyncHistory);
            }
            for (code, state) in spellings {
                state.validate()?;
                keys.push(LearnedEntry {
                    text: text.clone(),
                    code: code.clone(),
                    count: 1,
                });
            }
        }
        LearnedFrequencies::from_entries(keys)?;
        Ok(archive)
    }

    fn read(database: &Connection) -> Result<Self, Error> {
        let mut archive = Self::empty();
        let mut epochs = database
            .prepare("SELECT text, code, number, deleted, replica FROM learning_sync_epochs")?;
        let mut rows = epochs.query([])?;
        while let Some(row) = rows.next()? {
            let (text, code): (String, String) = (row.get(0)?, row.get(1)?);
            archive.word(&text, &code).epoch = Epoch {
                number: row.get(2)?,
                deleted: row.get(3)?,
                replica: row.get(4)?,
            };
        }
        let mut counts =
            database.prepare("SELECT text, code, replica, count FROM learning_sync_counts")?;
        let mut rows = counts.query([])?;
        while let Some(row) = rows.next()? {
            let (text, code): (String, String) = (row.get(0)?, row.get(1)?);
            archive
                .word(&text, &code)
                .counts
                .insert(row.get(2)?, row.get(3)?);
        }
        Ok(archive)
    }

    fn word(&mut self, text: &str, code: &str) -> &mut WordState {
        self.counts_by_word
            .entry(text.into())
            .or_default()
            .entry(code.into())
            .or_default()
    }

    fn merge(&mut self, incoming: Self) -> Vec<LearningChange> {
        let mut changed = Vec::new();
        for (text, spellings) in incoming.counts_by_word {
            for (code, state) in spellings {
                let local = self.word(&text, &code);
                let before = local.total();
                if local.merge(state) {
                    changed.push(LearningChange {
                        text: text.clone(),
                        code,
                        before,
                        after: local.total(),
                    });
                }
            }
        }
        changed
    }

    fn preview(mut self, incoming: Self, revision: LearningSyncRevision) -> LearningSyncPreview {
        let mut changes = self.merge(incoming);
        changes.retain(|change| change.before != change.after);
        LearningSyncPreview { revision, changes }
    }
}

impl Epoch {
    fn is_initial(&self) -> bool {
        self == &Self::default()
    }
}

impl WordState {
    fn validate(&self) -> Result<(), Error> {
        if (self.epoch.is_initial() && self.counts.is_empty())
            || (!self.epoch.is_initial()
                && (self.epoch.number <= 0 || !valid_replica(&self.epoch.replica)))
            || (self.counts.is_empty() && !self.epoch.deleted)
            || self
                .counts
                .iter()
                .any(|(replica, count)| !valid_replica(replica) || *count == 0)
        {
            return Err(Error::LearningSyncHistory);
        }
        Ok(())
    }

    fn total(&self) -> u32 {
        self.counts.values().copied().fold(0, u32::saturating_add)
    }

    fn merge(&mut self, incoming: Self) -> bool {
        match incoming.epoch.cmp(&self.epoch) {
            Ordering::Greater => {
                *self = incoming;
                true
            }
            Ordering::Less => false,
            Ordering::Equal => {
                let mut changed = false;
                for (replica, count) in incoming.counts {
                    let previous = self.counts.entry(replica).or_default();
                    if count > *previous {
                        *previous = count;
                        changed = true;
                    }
                }
                changed
            }
        }
    }
}
