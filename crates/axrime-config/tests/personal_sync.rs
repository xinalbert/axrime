use std::fs;

use axrime_config::{Error, SettingsStore, UserDictionaries};
use axrime_core::{Engine, KeyEvent, KeyOutcome, PersonalDictionary, PinyinDictionary};

#[test]
fn merges_offline_edits_and_restores_a_profile_without_reviving_deletions() {
    let dir = tempfile::tempdir().unwrap();
    let left = SettingsStore::new(dir.path().join("left.yaml"));
    let right = SettingsStore::new(dir.path().join("right.yaml"));
    let restored = SettingsStore::new(dir.path().join("restored.yaml"));

    let legacy = "version: 1\nentries:\n- {text: 长安, code: chang an}\n";
    fs::write(left.personal_dictionary_path(), legacy).unwrap();
    let old = left.export_personal_sync().unwrap();
    let initial = right.preview_personal_sync(&old).unwrap();
    assert!(!right.personal_dictionary_path().exists());
    assert_eq!(initial.added, PersonalDictionary::parse(legacy).unwrap());
    right.apply_personal_sync(&old, &initial.revision).unwrap();

    assert!(left.remove_user_candidate("长安", "chang an").unwrap());
    right.record_personal_phrase("长安", "zhang an").unwrap();
    assert!(right.remove_user_candidate("长安", "chang an").unwrap());
    right.record_personal_phrase("长安", "chang an").unwrap();
    let left_archive = left.export_personal_sync().unwrap();
    let right_archive = right.export_personal_sync().unwrap();

    let on_left = left.preview_personal_sync(&right_archive).unwrap();
    assert_eq!(
        on_left.added.iter().collect::<Vec<_>>(),
        [("长安", "zhang an")]
    );
    assert_eq!(on_left.removed, PersonalDictionary::default());
    let on_right = right.preview_personal_sync(&left_archive).unwrap();
    assert_eq!(
        on_right.removed.iter().collect::<Vec<_>>(),
        [("长安", "chang an")]
    );
    let expected = left
        .apply_personal_sync(&right_archive, &on_left.revision)
        .unwrap();
    assert_eq!(
        right
            .apply_personal_sync(&left_archive, &on_right.revision)
            .unwrap(),
        expected
    );
    let merged = left.export_personal_sync().unwrap();
    assert_eq!(right.export_personal_sync().unwrap(), merged);

    let preview = restored.preview_personal_sync(&merged).unwrap();
    assert_eq!(
        restored
            .apply_personal_sync(&merged, &preview.revision)
            .unwrap(),
        expected
    );
    let saved = fs::read(restored.personal_dictionary_path()).unwrap();
    for archive in [&old, &merged, &right_archive] {
        let preview = restored.preview_personal_sync(archive).unwrap();
        assert_eq!(preview.added, PersonalDictionary::default());
        assert_eq!(preview.removed, PersonalDictionary::default());
        assert_eq!(
            restored
                .apply_personal_sync(archive, &preview.revision)
                .unwrap(),
            expected
        );
        assert_eq!(
            fs::read(restored.personal_dictionary_path()).unwrap(),
            saved
        );
    }

    // An intentional addition after observing the deletion becomes a new live version.
    restored.record_personal_phrase("长安", "chang an").unwrap();
    let readded = restored.export_personal_sync().unwrap();
    let preview = left.preview_personal_sync(&readded).unwrap();
    assert_eq!(
        preview.added.iter().collect::<Vec<_>>(),
        [("长安", "chang an")]
    );
    let expected = left
        .apply_personal_sync(&readded, &preview.revision)
        .unwrap();
    let stale = left.preview_personal_sync(&left_archive).unwrap();
    assert_eq!(
        left.apply_personal_sync(&left_archive, &stale.revision)
            .unwrap(),
        expected
    );
}

#[test]
fn sync_changes_reach_an_existing_input_session_on_the_next_composition() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local.yaml");
    let local = SettingsStore::new(path.clone());
    let remote = SettingsStore::new(dir.path().join("remote.yaml"));
    let mut user = UserDictionaries::new(SettingsStore::new(path));
    let dictionary =
        PinyinDictionary::parse("name: sync\nversion: 1\n...\n星河\txing he\t50\n").unwrap();
    let mut session = Engine::new_pinyin(dictionary, 2).unwrap().new_session();
    user.prepare(&mut session, true);

    remote.record_personal_phrase("星合", "xing he").unwrap();
    let archive = remote.export_personal_sync().unwrap();
    let preview = local.preview_personal_sync(&archive).unwrap();
    local
        .apply_personal_sync(&archive, &preview.revision)
        .unwrap();
    user.prepare(&mut session, true);
    for key in "xinghe".chars() {
        session.process_key(KeyEvent::Char(key));
    }
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("星合".into())
    );

    remote.remove_user_candidate("星合", "xing he").unwrap();
    let archive = remote.export_personal_sync().unwrap();
    let preview = local.preview_personal_sync(&archive).unwrap();
    local
        .apply_personal_sync(&archive, &preview.revision)
        .unwrap();
    user.prepare(&mut session, true);
    for key in "xinghe".chars() {
        session.process_key(KeyEvent::Char(key));
    }
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("星河".into())
    );
}

#[test]
fn rejects_stale_previews_and_invalid_archives_without_replacing_the_dictionary() {
    let dir = tempfile::tempdir().unwrap();
    let local = SettingsStore::new(dir.path().join("local.yaml"));
    let remote = SettingsStore::new(dir.path().join("remote.yaml"));
    remote.record_personal_phrase("新词", "xin ci").unwrap();
    let archive = remote.export_personal_sync().unwrap();
    let preview = local.preview_personal_sync(&archive).unwrap();

    local.record_personal_phrase("旧词", "jiu ci").unwrap();
    assert!(matches!(
        local.apply_personal_sync(&archive, &preview.revision),
        Err(Error::PersonalDictionaryConflict)
    ));
    let preview = local.preview_personal_sync(&archive).unwrap();
    local.export_personal_sync().unwrap();
    assert!(matches!(
        local.apply_personal_sync(&archive, &preview.revision),
        Err(Error::PersonalDictionaryConflict)
    ));

    let preview = local.preview_personal_sync(&archive).unwrap();
    let saved = fs::read(local.personal_dictionary_path()).unwrap();
    for invalid in [
        "version: 1\nentries: []".to_string(),
        archive.replacen("version: 1", "version: 2", 1),
        archive.replacen("counter: 1", "counter: 2", 1),
    ] {
        assert!(
            local
                .apply_personal_sync(&invalid, &preview.revision)
                .is_err()
        );
        assert_eq!(fs::read(local.personal_dictionary_path()).unwrap(), saved);
    }
}
