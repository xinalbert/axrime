use std::fs;

use axrime_config::{Error, SettingsStore, UserDictionaries};
use axrime_core::{
    Engine, KeyEvent, KeyOutcome, LearnedEntry, LearnedFrequencies, PinyinDictionary,
};

fn pick_ni(session: &mut axrime_core::Session, key: KeyEvent) -> KeyOutcome {
    for key in "ni".chars() {
        session.process_key(KeyEvent::Char(key));
    }
    session.process_key(key)
}

fn engine() -> Engine {
    let dictionary =
        PinyinDictionary::parse("name: sync\nversion: 1\n...\n你\tni\t80\n妮\tni\t10\n").unwrap();
    Engine::new_pinyin(dictionary, 2).unwrap()
}

fn select_ni(store: &SettingsStore, times: usize) {
    let user = UserDictionaries::new(SettingsStore::new(store.path().into()));
    let engine = engine();
    for _ in 0..times {
        let mut session = engine.new_session();
        session.set_learning(Some(Default::default()));
        assert_eq!(
            pick_ni(&mut session, KeyEvent::Char('2')),
            KeyOutcome::Commit("妮".into())
        );
        user.finish_selection(&mut session, false).unwrap();
    }
}

fn apply(store: &SettingsStore, archive: &str) -> LearnedFrequencies {
    let preview = store.preview_learning_sync(archive).unwrap();
    store
        .apply_learning_sync(archive, &preview.revision)
        .unwrap()
}

#[test]
fn merges_per_device_counts_and_offline_resets_without_replaying_old_selections() {
    let dir = tempfile::tempdir().unwrap();
    let left = SettingsStore::new(dir.path().join("left.yaml"));
    let right = SettingsStore::new(dir.path().join("right.yaml"));
    let restored = SettingsStore::new(dir.path().join("restored.yaml"));

    select_ni(&left, 2);
    let initial = left.export_learning_sync().unwrap();
    assert_eq!(apply(&right, &initial).count("妮", "ni"), 2);
    select_ni(&left, 1);
    select_ni(&right, 3);
    let a = left.export_learning_sync().unwrap();
    let b = right.export_learning_sync().unwrap();
    let preview = left.preview_learning_sync(&b).unwrap();
    assert_eq!(
        (preview.changes[0].before, preview.changes[0].after),
        (3, 6)
    );
    assert_eq!(left.learned_frequencies().unwrap().count("妮", "ni"), 3);
    assert_eq!(apply(&left, &b).count("妮", "ni"), 6);
    assert_eq!(apply(&right, &a).count("妮", "ni"), 6);
    let merged = left.export_learning_sync().unwrap();
    assert_eq!(right.export_learning_sync().unwrap(), merged);
    assert!(left.preview_learning_sync(&b).unwrap().changes.is_empty());
    assert_eq!(apply(&left, &b).count("妮", "ni"), 6);

    assert!(left.remove_user_candidate("妮", "ni").unwrap());
    select_ni(&right, 4);
    let old = right.export_learning_sync().unwrap();
    let removed = left.export_learning_sync().unwrap();
    let preview = right.preview_learning_sync(&removed).unwrap();
    assert_eq!(
        (preview.changes[0].before, preview.changes[0].after),
        (10, 0)
    );
    assert_eq!(apply(&right, &removed).count("妮", "ni"), 0);
    assert_eq!(apply(&left, &old).count("妮", "ni"), 0);

    assert_eq!(apply(&restored, &removed).count("妮", "ni"), 0);
    assert_eq!(apply(&restored, &old).count("妮", "ni"), 0);
    select_ni(&restored, 2);
    select_ni(&left, 1);
    let relearned = restored.export_learning_sync().unwrap();
    assert_eq!(apply(&left, &relearned).count("妮", "ni"), 3);
    assert_eq!(apply(&left, &removed).count("妮", "ni"), 3);
}

#[test]
fn preserves_v1_data_and_updates_an_existing_input_session_after_confirmation() {
    let dir = tempfile::tempdir().unwrap();
    let local = SettingsStore::new(dir.path().join("local.yaml"));
    let remote = SettingsStore::new(dir.path().join("remote.yaml"));
    let legacy = "version: 1\nentries:\n- {text: 你, code: ni, count: 1}\n";
    fs::write(local.learned_frequencies_path(), legacy).unwrap();
    select_ni(&remote, 2);
    let archive = remote.export_learning_sync().unwrap();

    let first = local.preview_learning_sync(&archive).unwrap();
    assert_eq!((first.changes[0].before, first.changes[0].after), (0, 2));
    assert!(!local.learned_database_path().exists());

    let mut user = UserDictionaries::new(SettingsStore::new(local.path().into()));
    let mut session = engine().new_session();
    user.prepare(&mut session, true);
    assert_eq!(
        pick_ni(&mut session, KeyEvent::Space),
        KeyOutcome::Commit("你".into())
    );
    let first = local
        .apply_learning_sync(&archive, &first.revision)
        .unwrap();
    assert_eq!(first.count("你", "ni"), 1);
    assert_eq!(first.count("妮", "ni"), 2);
    assert_eq!(
        fs::read_to_string(local.learned_frequencies_path()).unwrap(),
        legacy
    );
    user.prepare(&mut session, true);
    assert_eq!(
        pick_ni(&mut session, KeyEvent::Space),
        KeyOutcome::Commit("妮".into())
    );

    let backed_up = first.to_yaml().unwrap();
    assert_eq!(LearnedFrequencies::parse(&backed_up).unwrap(), first);
    local
        .update_learned_frequencies(LearnedFrequencies::default(), first)
        .unwrap();
    let cleared = local.export_learning_sync().unwrap();
    assert!(apply(&remote, &cleared).entries().is_empty());
    user.prepare(&mut session, true);
    assert_eq!(
        pick_ni(&mut session, KeyEvent::Space),
        KeyOutcome::Commit("你".into())
    );
}

#[test]
fn rejects_stale_previews_and_converges_when_an_absolute_edit_conflicts_with_a_deletion() {
    let dir = tempfile::tempdir().unwrap();
    let left = SettingsStore::new(dir.path().join("left.yaml"));
    let right = SettingsStore::new(dir.path().join("right.yaml"));
    select_ni(&left, 3);
    let initial = left.export_learning_sync().unwrap();
    let preview = right.preview_learning_sync(&initial).unwrap();
    select_ni(&right, 1);
    assert!(matches!(
        right.apply_learning_sync(&initial, &preview.revision),
        Err(Error::LearningConflict)
    ));
    let before = apply(&right, &initial);
    assert_eq!(before.count("妮", "ni"), 4);

    left.remove_user_candidate("妮", "ni").unwrap();
    select_ni(&left, 1);
    let reduced = LearnedFrequencies::from_entries(vec![LearnedEntry {
        text: "妮".into(),
        code: "ni".into(),
        count: 2,
    }])
    .unwrap();
    right.update_learned_frequencies(reduced, before).unwrap();
    let a = left.export_learning_sync().unwrap();
    let b = right.export_learning_sync().unwrap();

    assert_eq!(apply(&left, &b).count("妮", "ni"), 1);
    assert_eq!(apply(&right, &a).count("妮", "ni"), 1);
    let saved = right.export_learning_sync().unwrap();
    let preview = right.preview_learning_sync(&a).unwrap();
    for invalid in [
        a.replacen("version: 1", "version: 2", 1),
        "version: 1\nentries: []".into(),
        "version: 1\ncounts_by_word: {妮: {ni: {counts: {invalid: 1}}}}".into(),
    ] {
        assert!(
            right
                .apply_learning_sync(&invalid, &preview.revision)
                .is_err()
        );
        assert_eq!(right.export_learning_sync().unwrap(), saved);
    }
}
