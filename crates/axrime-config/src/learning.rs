use std::path::PathBuf;
use std::sync::Arc;

use axrime_core::{Candidate, LearnedEntry, LearnedFrequencies};
use rusqlite::{Connection, Transaction, TransactionBehavior, params};

use crate::learning_sync::{self, SYNC_DATABASE_VERSION};
use crate::{Error, SettingsStore};

pub(crate) const VERSION: i64 = 1;

/// Shares an immutable ranking snapshot across sessions and reads only changed
/// counts after a selection. Explicit edits invalidate the full snapshot.
#[derive(Default)]
pub struct LearningCache {
    database: Option<Connection>,
    path: Option<PathBuf>,
    revision: Option<i64>,
    frequencies: Arc<LearnedFrequencies>,
}

impl LearningCache {
    pub fn snapshot(&mut self, settings: &SettingsStore) -> Result<Arc<LearnedFrequencies>, Error> {
        let path = settings.learned_database_path();
        if self.path.as_ref() != Some(&path) {
            *self = Self::default();
            self.path = Some(path);
        }
        if self.database.is_none() {
            self.database = settings.open_learning_database(false)?;
        }
        let Some(database) = self.database.as_mut() else {
            return Ok(self.frequencies.clone());
        };

        let transaction = database.transaction()?;
        let (revision, replacement) = transaction.query_row(
            "SELECT revision, replacement FROM learning_state WHERE id = 1",
            [],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
        )?;
        if self.revision != Some(revision) {
            let previous = self.revision.filter(|old| *old >= replacement);
            let entries = read_counts(&transaction, previous)?;
            transaction.commit()?;
            if previous.is_some() {
                Arc::make_mut(&mut self.frequencies).apply_counts(entries);
            } else {
                self.frequencies = Arc::new(entries);
            }
            self.revision = Some(revision);
        } else {
            transaction.commit()?;
        }
        Ok(self.frequencies.clone())
    }
}

impl SettingsStore {
    pub fn learned_database_path(&self) -> PathBuf {
        self.path_with_suffix(".learning.sqlite3")
    }

    /// The legacy version 1 YAML remains available when a database is migrated.
    pub fn learned_frequencies_path(&self) -> PathBuf {
        self.path_with_suffix(".learning.yaml")
    }

    pub(crate) fn open_learning_database(&self, create: bool) -> Result<Option<Connection>, Error> {
        let path = self.learned_database_path();
        let database_store = SettingsStore::new(path.clone());
        let legacy = SettingsStore::new(self.learned_frequencies_path());
        if !path
            .try_exists()
            .map_err(|error| database_store.io_error(error))?
        {
            if !create
                && !legacy
                    .path
                    .try_exists()
                    .map_err(|error| legacy.io_error(error))?
            {
                return Ok(None);
            }
            let (parent, _lock) = database_store.write_lock()?;
            if !path
                .try_exists()
                .map_err(|error| database_store.io_error(error))?
            {
                tempfile::NamedTempFile::new_in(parent)
                    .map_err(|error| database_store.io_error(error))?
                    .persist_noclobber(&path)
                    .map_err(|error| database_store.io_error(error.error))?;
            }
        }
        let mut database = Connection::open(path)?;
        let version = database_version(&database)?;
        if version == 0 {
            let (_, _lock) = database_store.write_lock()?;
            let version = database_version(&database)?;
            if version == 0 {
                database.pragma_update(None, "journal_mode", "WAL")?;
                let transaction =
                    database.transaction_with_behavior(TransactionBehavior::Immediate)?;
                transaction.execute_batch(
                    "CREATE TABLE learning_state (
                        id INTEGER PRIMARY KEY CHECK (id = 1),
                        revision INTEGER NOT NULL,
                        replacement INTEGER NOT NULL
                    );
                    INSERT INTO learning_state VALUES (1, 0, 0);
                    CREATE TABLE learned_entries (
                        text TEXT NOT NULL,
                        code TEXT NOT NULL,
                        count INTEGER NOT NULL CHECK (count BETWEEN 1 AND 4294967295),
                        revision INTEGER NOT NULL,
                        PRIMARY KEY (text, code)
                    ) WITHOUT ROWID;
                    CREATE INDEX learned_revision ON learned_entries (revision);",
                )?;
                if let Some(source) = legacy.read_source()? {
                    insert_counts(&transaction, &LearnedFrequencies::parse(&source)?, 0)?;
                }
                transaction.pragma_update(None, "user_version", VERSION)?;
                transaction.commit()?;
            } else if !matches!(version, VERSION | SYNC_DATABASE_VERSION) {
                return Err(Error::LearningDatabaseVersion(version));
            }
        } else if !matches!(version, VERSION | SYNC_DATABASE_VERSION) {
            return Err(Error::LearningDatabaseVersion(version));
        }
        Ok(Some(database))
    }

    pub fn learned_frequencies(&self) -> Result<LearnedFrequencies, Error> {
        match self.open_learning_database(false)? {
            Some(database) => read_counts(&database, None),
            None => Ok(LearnedFrequencies::default()),
        }
    }

    pub fn update_learned_frequencies(
        &self,
        frequencies: LearnedFrequencies,
        expected: LearnedFrequencies,
    ) -> Result<LearnedFrequencies, Error> {
        let frequencies = frequencies.validate()?;
        let expected = expected.validate()?;
        let mut database = self
            .open_learning_database(true)?
            .expect("creation requested");
        let transaction = database.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current = read_counts(&transaction, None)?;
        if current != expected {
            return Err(Error::LearningConflict);
        }
        if frequencies != current {
            if let Some(replica) = learning_sync::replica(&transaction)? {
                learning_sync::record_edit(&transaction, &replica, &current, &frequencies)?;
            }
            let revision = advance_revision(&transaction, true)?;
            transaction.execute("DELETE FROM learned_entries", [])?;
            insert_counts(&transaction, &frequencies, revision)?;
        }
        transaction.commit()?;
        Ok(frequencies)
    }

    pub fn record_selections(&self, candidates: &[Candidate]) -> Result<(), Error> {
        let mut keys = candidates
            .iter()
            .filter_map(LearnedFrequencies::selection_key)
            .peekable();
        if keys.peek().is_none() {
            return Ok(());
        }
        let (_, _settings_lock) = self.write_lock()?;
        if !self.read()?.input.learn_from_selection {
            return Ok(());
        }
        let mut database = self
            .open_learning_database(true)?
            .expect("creation requested");
        let transaction = database.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let revision = advance_revision(&transaction, false)?;
        let replica = learning_sync::replica(&transaction)?;
        {
            let mut update = transaction.prepare(
                "INSERT INTO learned_entries (text, code, count, revision) VALUES (?1, ?2, 1, ?3)
                 ON CONFLICT (text, code) DO UPDATE SET
                    count = min(learned_entries.count + 1, 4294967295),
                    revision = excluded.revision",
            )?;
            for (text, code) in keys {
                update.execute(params![text, code, revision])?;
                if let Some(replica) = &replica {
                    learning_sync::add_count(&transaction, text, code, replica, 1)?;
                }
            }
        }
        transaction.commit()?;
        Ok(())
    }

    pub(crate) fn remove_learned_candidate(&self, text: &str, code: &str) -> Result<bool, Error> {
        let Some(mut database) = self.open_learning_database(false)? else {
            return Ok(false);
        };
        let transaction = database.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let removed = transaction.execute(
            "DELETE FROM learned_entries WHERE text = ?1 AND code = ?2",
            params![text, code],
        )? != 0;
        if removed {
            if let Some(replica) = learning_sync::replica(&transaction)? {
                learning_sync::reset(&transaction, text, code, &replica, 0)?;
            }
            advance_revision(&transaction, true)?;
        }
        transaction.commit()?;
        Ok(removed)
    }
}

pub(crate) fn database_version(database: &Connection) -> Result<i64, rusqlite::Error> {
    database.pragma_query_value(None, "user_version", |row| row.get(0))
}

pub(crate) fn read_counts(
    database: &Connection,
    since: Option<i64>,
) -> Result<LearnedFrequencies, Error> {
    let mut statement = database
        .prepare_cached("SELECT text, code, count FROM learned_entries WHERE revision > ?1")?;
    let rows = statement
        .query_map([since.unwrap_or(-1)], |row| {
            Ok(LearnedEntry {
                text: row.get(0)?,
                code: row.get(1)?,
                count: row.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(LearnedFrequencies::from_entries(rows)?)
}

fn insert_counts(
    database: &Connection,
    frequencies: &LearnedFrequencies,
    revision: i64,
) -> Result<(), rusqlite::Error> {
    let mut insert = database.prepare(
        "INSERT INTO learned_entries (text, code, count, revision) VALUES (?1, ?2, ?3, ?4)",
    )?;
    for entry in frequencies.entries() {
        insert.execute(params![entry.text, entry.code, entry.count, revision])?;
    }
    Ok(())
}

pub(crate) fn advance_revision(
    transaction: &Transaction<'_>,
    replaced: bool,
) -> Result<i64, rusqlite::Error> {
    transaction.query_row(
        "UPDATE learning_state
         SET revision = revision + 1, replacement = CASE WHEN ?1 THEN revision + 1 ELSE replacement END
         WHERE id = 1 RETURNING revision",
        [replaced],
        |row| row.get(0),
    )
}
