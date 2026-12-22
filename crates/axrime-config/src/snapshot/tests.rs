use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use axrime_core::{Engine, KeyEvent, KeyOutcome, TableDictionary};

use crate::{DEFAULT_CANDIDATE_COUNT, SettingsSnapshot, SettingsStore, Theme};

fn replace(path: &Path, yaml: &str) {
    SettingsStore::new(path.to_path_buf())
        .replace_source(path.parent().unwrap(), yaml)
        .unwrap();
}

fn wait_for(snapshot: &SettingsSnapshot, count: usize, theme: Theme) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !snapshot.current().is_some_and(|settings| {
        settings.input.candidate_count == count && settings.appearance.theme == theme
    }) {
        assert!(Instant::now() < deadline, "settings did not refresh");
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn settings_refresh_after_first_save_and_keep_existing_candidate_numbers() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("config.yaml");
    let store = SettingsStore::new(path.clone());
    let snapshot = SettingsSnapshot::start(SettingsStore::new(path)).unwrap();
    wait_for(&snapshot, DEFAULT_CANDIDATE_COUNT, Theme::System);

    store.set_candidate_count(2, None).unwrap();
    wait_for(&snapshot, 2, Theme::System);

    let dictionary = TableDictionary::parse(include_str!(
        "../../../axrime-core/tests/fixtures/mini_table.dict.yaml"
    ))
    .unwrap();
    let engine = Engine::new(dictionary, DEFAULT_CANDIDATE_COUNT).unwrap();
    let mut session = engine.new_session();
    let page_size = || {
        snapshot
            .current()
            .map(|settings| settings.input.candidate_count)
    };
    session.process_key_with_page_size(KeyEvent::Char('a'), page_size);
    let page = session.view().page.unwrap();
    assert_eq!(session.view().preedit, "a");
    assert_eq!(page.candidates[0].text.as_ref(), "甲");
    assert_eq!(page.candidates[1].text.as_ref(), "乙");
    session.process_key_with_page_size(KeyEvent::PageDown, page_size);
    assert_eq!(
        session.view().page.unwrap().candidates[0].text.as_ref(),
        "丙"
    );

    replace(
        store.path(),
        "version: 1\ninput: {candidate_count: 1}\nappearance: {theme: dark}\n",
    );
    wait_for(&snapshot, 1, Theme::Dark);
    assert_eq!(
        session.process_key_with_page_size(KeyEvent::Char('1'), page_size),
        KeyOutcome::Commit("丙".into())
    );
    assert!(session.view().preedit.is_empty());
    session.process_key_with_page_size(KeyEvent::Char('a'), page_size);
    let page = session.view().page.unwrap();
    assert_eq!(page.candidates.len(), 1);
    assert_eq!(page.candidates[0].text.as_ref(), "甲");
}

#[test]
fn invalid_settings_preserve_the_last_snapshot_until_the_file_is_replaced() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("config.yaml");
    replace(&path, "version: 1\ninput: {candidate_count: 2}\n");
    let snapshot = SettingsSnapshot::start(SettingsStore::new(path.clone())).unwrap();
    wait_for(&snapshot, 2, Theme::System);

    replace(&path, "version: 1\ninput: {candidate_count: 99}\n");
    thread::sleep(Duration::from_millis(500));
    wait_for(&snapshot, 2, Theme::System);
    replace(&path, "version: 1\ninput: {candidate_count: 3}\n");
    wait_for(&snapshot, 3, Theme::System);
    std::fs::remove_file(path).unwrap();
    wait_for(&snapshot, DEFAULT_CANDIDATE_COUNT, Theme::System);
}

#[cfg(windows)]
#[test]
fn saving_retries_if_a_reader_briefly_prevents_replacement() {
    use std::fs::OpenOptions;
    use std::os::windows::fs::OpenOptionsExt;

    let directory = tempfile::tempdir().unwrap();
    let store = SettingsStore::new(directory.path().join("config.yaml"));
    store.set_candidate_count(2, None).unwrap();

    const FILE_SHARE_READ: u32 = 1;
    const FILE_SHARE_WRITE: u32 = 2;
    let reader = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(store.path())
        .unwrap();
    assert!(std::fs::remove_file(store.path()).is_err());
    let release = thread::spawn(move || {
        thread::sleep(Duration::from_millis(20));
        drop(reader);
    });
    let saved = store.set_candidate_count(3, Some(2));
    release.join().unwrap();
    assert_eq!(saved.unwrap().input.candidate_count, 3);
    assert_eq!(store.read().unwrap().input.candidate_count, 3);
}
