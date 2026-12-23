use std::fs;

use axrime_config::{
    Appearance, CandidateLayout, Error, LearningCache, NumberAlignment, Settings, SettingsStore,
    Theme, UserDictionaries,
};
use axrime_core::{
    Engine, KeyEvent, KeyOutcome, LearnedEntry, LearnedFrequencies, PersonalDictionary,
    PinyinDictionary,
};

#[test]
fn a_selection_updates_user_data_only_after_frontend_delivery() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.yaml");
    let store = SettingsStore::new(path.clone());
    let mut user = UserDictionaries::new(SettingsStore::new(path));
    let dictionary =
        PinyinDictionary::parse("name: smoke\nversion: 1\n...\n你\tni\t80\n妮\tni\t10\n").unwrap();
    let mut session = Engine::new_pinyin(dictionary, 2).unwrap().new_session();

    for action in ["cancel", "sensitive", "deliver"] {
        user.prepare(&mut session, true);
        for key in "ni".chars() {
            session.process_key(KeyEvent::Char(key));
        }
        assert_eq!(
            session.process_key(KeyEvent::Char('2')),
            KeyOutcome::Commit("妮".into())
        );
        assert!(!store.learned_database_path().exists(), "{action}");
        if action == "cancel" {
            session.reset();
        }
        user.finish_selection(&mut session, action == "sensitive")
            .unwrap();
    }
    user.finish_selection(&mut session, false).unwrap();
    assert_eq!(store.learned_frequencies().unwrap().count("妮", "ni"), 1);

    user.prepare(&mut session, true);
    for key in "ni".chars() {
        session.process_key(KeyEvent::Char(key));
    }
    assert_eq!(
        session
            .selected_dictionary_candidate()
            .unwrap()
            .text
            .as_ref(),
        "妮"
    );
    assert!(user.delete_candidate(&mut session, true).unwrap());
    assert_eq!(session.view().preedit, "ni");
    assert_eq!(
        session.process_key(KeyEvent::Space),
        KeyOutcome::Commit("你".into())
    );
    assert_eq!(store.learned_frequencies().unwrap().count("妮", "ni"), 0);
}

#[test]
fn merges_composed_phrases_with_editable_personal_dictionary() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.yaml");
    let store = SettingsStore::new(path.clone());
    let mut draft = PersonalDictionary::default();
    assert!(draft.insert("星河", "xing he").unwrap());
    let draft = store
        .update_personal_dictionary(draft, &PersonalDictionary::default())
        .unwrap();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            store
                .record_personal_phrase("章易诺", "zhang yi nuo")
                .unwrap()
        });
        scope.spawn(|| store.record_personal_phrase("林子琪", "lin zi qi").unwrap());
    });
    store
        .record_personal_phrase("章易诺", "zhang yi nuo")
        .unwrap();

    let reopened = SettingsStore::new(path);
    let merged = reopened.personal_dictionary().unwrap();
    let mut expected = draft.clone();
    assert!(expected.insert("章易诺", "zhang yi nuo").unwrap());
    assert!(expected.insert("林子琪", "lin zi qi").unwrap());
    assert_eq!(merged, expected);
    let backup = merged.to_yaml().unwrap();
    assert_eq!(PersonalDictionary::parse(&backup).unwrap(), merged);
    assert!(matches!(
        reopened.update_personal_dictionary(draft.clone(), &draft),
        Err(Error::PersonalDictionaryConflict)
    ));
    reopened
        .update_personal_dictionary(draft.clone(), &merged)
        .unwrap();
    reopened
        .update_with_learning(5, Some(5), None, Some((false, true)))
        .unwrap();
    reopened
        .record_personal_phrase("章易诺", "zhang yi nuo")
        .unwrap();
    assert_eq!(reopened.personal_dictionary().unwrap(), draft);
}

#[test]
fn removes_only_the_selected_spelling_from_both_user_stores() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("config.yaml");
    let store = SettingsStore::new(file.clone());
    let mut personal = PersonalDictionary::default();
    personal.insert("长安", "chang an").unwrap();
    personal.insert("长安", "zhang an").unwrap();
    let saved = store
        .update_personal_dictionary(personal, &PersonalDictionary::default())
        .unwrap();
    let frequencies = axrime_core::LearnedFrequencies::parse(concat!(
        "version: 1\nentries:\n",
        "- {text: 长安, code: chang an, count: 2}\n",
        "- {text: 长安, code: zhang an, count: 3}\n",
        "- {text: 常安, code: chang an, count: 5}\n",
    ))
    .unwrap();
    store
        .update_learned_frequencies(frequencies, Default::default())
        .unwrap();
    store
        .update_with_learning(5, Some(5), None, Some((false, true)))
        .unwrap();

    assert!(store.remove_user_candidate("长安", "chang an").unwrap());
    assert!(!store.remove_user_candidate("长安", "chang an").unwrap());
    let reopened = SettingsStore::new(file);
    let mut remaining = PersonalDictionary::default();
    remaining.insert("长安", "zhang an").unwrap();
    assert_eq!(reopened.personal_dictionary().unwrap(), remaining);
    assert!(matches!(
        reopened.update_personal_dictionary(saved.clone(), &saved),
        Err(Error::PersonalDictionaryConflict)
    ));
    let learning = reopened.learned_frequencies().unwrap();
    assert_eq!(learning.count("长安", "chang an"), 0);
    assert_eq!(learning.count("长安", "zhang an"), 3);
    assert_eq!(learning.count("常安", "chang an"), 5);
    assert!(reopened.remove_user_candidate("常安", "chang an").unwrap());
    assert_eq!(
        reopened
            .learned_frequencies()
            .unwrap()
            .count("常安", "chang an"),
        0
    );
}

#[test]
fn learning_defaults_on_and_explicit_opt_out_survives_reopening() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.yaml");
    let store = SettingsStore::new(path.clone());
    assert!(store.read().unwrap().input.learn_from_selection);
    let old_config = "version: 1\ninput: {candidate_count: 2}\n";
    fs::write(&path, old_config).unwrap();
    assert!(store.read().unwrap().input.learn_from_selection);
    assert!(
        Settings::from_backup_yaml(old_config)
            .unwrap()
            .input
            .learn_from_selection
    );
    let dictionary = PinyinDictionary::parse("name: test\nversion: 1\n...\n你\tni\t50\n").unwrap();
    let mut session = Engine::new_pinyin(dictionary, 2).unwrap().new_session();
    session.set_learning(Some(Default::default()));
    for key in "ni".chars().map(KeyEvent::Char).chain([KeyEvent::Space]) {
        session.process_key(key);
    }
    let selected = session.take_selected_candidates();
    assert_eq!(selected.len(), 1);
    store.record_selections(&selected).unwrap();
    assert_eq!(store.learned_frequencies().unwrap().count("你", "ni"), 1);

    let disabled = store
        .update_with_learning(2, Some(2), None, Some((false, true)))
        .unwrap();
    let backup = disabled.to_yaml().unwrap();
    assert!(
        !Settings::from_backup_yaml(&backup)
            .unwrap()
            .input
            .learn_from_selection
    );
    let reopened = SettingsStore::new(path);
    assert!(!reopened.read().unwrap().input.learn_from_selection);
    reopened.record_selections(&selected).unwrap();
    assert_eq!(reopened.learned_frequencies().unwrap().count("你", "ni"), 1);
    assert!(matches!(
        reopened.update_with_learning(2, Some(2), None, Some((true, true))),
        Err(Error::LearningConflict)
    ));
    reopened
        .update_with_learning(2, Some(2), None, Some((true, false)))
        .unwrap();
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| store.record_selections(&selected).unwrap());
        }
    });
    assert_eq!(reopened.learned_frequencies().unwrap().count("你", "ni"), 5);
}

#[test]
fn migrates_large_legacy_frequency_files_and_updates_live_snapshots() {
    let dir = tempfile::tempdir().unwrap();
    let store = SettingsStore::new(dir.path().join("config.yaml"));
    let mut entries: Vec<_> = (0..20_000)
        .map(|index| LearnedEntry {
            text: format!("测试词条{index}"),
            code: "ni".into(),
            count: 1,
        })
        .collect();
    entries.push(LearnedEntry {
        text: "你".into(),
        code: "ni".into(),
        count: 4,
    });
    let legacy = LearnedFrequencies::from_entries(entries).unwrap();
    let yaml = legacy.to_yaml().unwrap();
    fs::write(store.learned_frequencies_path(), &yaml).unwrap();

    let mut cache = LearningCache::default();
    let before = cache.snapshot(&store).unwrap();
    assert_eq!(*before, legacy);
    assert_eq!(before.entries().len(), 20_001);
    assert!(store.learned_database_path().exists());

    let dictionary = PinyinDictionary::parse("name: test\nversion: 1\n...\n你\tni\t50\n").unwrap();
    let mut session = Engine::new_pinyin(dictionary, 2).unwrap().new_session();
    session.set_learning(Some(before.clone()));
    for key in "ni".chars().map(KeyEvent::Char).chain([KeyEvent::Space]) {
        session.process_key(key);
    }
    store
        .record_selections(&session.take_selected_candidates())
        .unwrap();
    let after = cache.snapshot(&store).unwrap();
    assert_eq!(before.count("你", "ni"), 4);
    assert_eq!(after.count("你", "ni"), 5);
    assert_eq!(after.count("测试词条19999", "ni"), 1);
    assert_eq!(after.entries().len(), 20_001);
    assert!(std::sync::Arc::ptr_eq(
        &after,
        &cache.snapshot(&store).unwrap()
    ));
    assert_eq!(
        fs::read_to_string(store.learned_frequencies_path()).unwrap(),
        yaml
    );

    assert!(matches!(
        store.update_learned_frequencies(LearnedFrequencies::default(), (*before).clone()),
        Err(Error::LearningConflict)
    ));
    assert!(store.remove_user_candidate("你", "ni").unwrap());
    let removed = cache.snapshot(&store).unwrap();
    assert_eq!(removed.count("你", "ni"), 0);
    assert_eq!(removed.entries().len(), 20_000);
    store
        .update_learned_frequencies(legacy.clone(), (*removed).clone())
        .unwrap();
    assert_eq!(*cache.snapshot(&store).unwrap(), legacy);
}

#[test]
fn a_failed_legacy_migration_can_be_retried_without_losing_the_source() {
    let directory = tempfile::tempdir().unwrap();
    let store = SettingsStore::new(directory.path().join("settings.yaml"));
    let legacy = store.learned_frequencies_path();
    let invalid = "version: 2\nentries: []\n";
    fs::write(&legacy, invalid).unwrap();
    assert!(matches!(
        store.learned_frequencies(),
        Err(Error::Learning(_))
    ));
    assert_eq!(fs::read_to_string(&legacy).unwrap(), invalid);
    let repaired = "version: 1\nentries:\n- {text: 妮, code: ni, count: 4}\n";
    fs::write(&legacy, repaired).unwrap();
    assert_eq!(store.learned_frequencies().unwrap().count("妮", "ni"), 4);
    assert_eq!(fs::read_to_string(&legacy).unwrap(), repaired);
}

#[test]
fn loads_defaults_and_edits_only_the_managed_yaml_field() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.yaml");
    let store = SettingsStore::new(path.clone());
    assert_eq!(store.read().unwrap(), Settings::default());
    assert!(!path.exists());

    let before = "# My settings\nversion: 1\ninput:\n  candidate_count: 5 # Per page\n  experimental: true\nplugin:\n  names: [one, two]\n";
    fs::write(&path, before).unwrap();
    let saved = store.set_candidate_count(2, Some(5)).unwrap();
    assert_eq!(saved.input.candidate_count, 2);
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        before.replace("candidate_count: 5", "candidate_count: 2")
    );
    assert_eq!(store.read().unwrap(), saved);
}

#[test]
fn adds_missing_fields_without_discarding_yaml() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.yaml");
    let store = SettingsStore::new(path.clone());
    for source in [
        "# local settings",
        "version: 1\ncustom: true # keep\n",
        "input: {custom: true} # keep\n",
        "{}\n",
    ] {
        fs::write(&path, source).unwrap();
        let saved = store.set_candidate_count(7, None).unwrap();
        assert_eq!(saved.input.candidate_count, 7, "{source}");
        let edited = fs::read_to_string(&path).unwrap();
        assert_eq!(store.read().unwrap(), saved);
        for marker in ["# local settings", "# keep", "custom: true"] {
            assert!(
                !source.contains(marker) || edited.contains(marker),
                "{edited}"
            );
        }
    }
}

#[test]
fn rejects_invalid_values_versions_and_stale_updates() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.yaml");
    let store = SettingsStore::new(path.clone());
    assert!(matches!(
        store.set_candidate_count(0, None),
        Err(Error::CandidateCount(0))
    ));
    assert!(!path.exists());

    store.set_candidate_count(3, Some(5)).unwrap();
    assert!(matches!(
        store.set_candidate_count(9, Some(5)),
        Err(Error::Conflict(3))
    ));
    assert_eq!(store.read().unwrap().input.candidate_count, 3);

    for source in [
        "version: 2\n",
        "input: [\n",
        "input:\n  candidate_count: 10\n",
    ] {
        fs::write(&path, source).unwrap();
        assert!(store.set_candidate_count(2, None).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
    }
}

#[test]
fn exports_the_integer_control_bounds_and_default() {
    let schema = Settings::schema().to_value();
    let field = &schema["$defs"]["Input"]["properties"]["candidate_count"];
    assert_eq!(field["type"], "integer");
    assert_eq!(field["default"], 5);
    assert_eq!(field["minimum"].as_f64(), Some(1.0));
    assert_eq!(field["maximum"].as_f64(), Some(9.0));
}

#[test]
fn saves_and_resets_appearance_without_discarding_unmanaged_content() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.yaml");
    let store = SettingsStore::new(path.clone());
    fs::write(
        &path,
        "input: {candidate_count: 5} # Keep\nappearance:\n  extra: true # Keep\nplugin: other\n",
    )
    .unwrap();
    let defaults = Appearance::default();
    assert_eq!(store.read().unwrap().appearance, defaults);
    let custom = Appearance {
        theme: Theme::Dark,
        layout: CandidateLayout::Horizontal,
        number_alignment: NumberAlignment::Top,
        font_family: Some("Hiragino Sans GB".into()),
        background: Some("#112233".to_owned().try_into().unwrap()),
        highlight: Some("#22CCFF".to_owned().try_into().unwrap()),
    };
    let saved = store
        .update(3, Some(5), Some((custom.clone(), defaults.clone())))
        .unwrap();
    assert_eq!(saved.input.candidate_count, 3);
    assert_eq!(saved.appearance, custom);
    assert_eq!(store.read().unwrap(), saved);
    let source = fs::read_to_string(&path).unwrap();
    for line in [
        "# Keep",
        "extra: true # Keep",
        "plugin: other",
        "number_alignment: top",
        "font_family: Hiragino Sans GB",
    ] {
        assert!(source.contains(line), "{source}");
    }
    assert!(matches!(
        store.update(2, Some(3), Some((defaults.clone(), defaults.clone()))),
        Err(Error::AppearanceConflict)
    ));
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    assert_eq!(
        store
            .update(3, Some(3), Some((defaults.clone(), custom)))
            .unwrap()
            .appearance,
        defaults
    );
    assert_eq!(store.read().unwrap().appearance, defaults);
}

#[test]
fn rejects_non_hex_colors() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.yaml");
    let store = SettingsStore::new(path.clone());
    for color in ["#12", "#12eeff88", "#12😺", "orange"] {
        fs::write(&path, format!("appearance: {{background: '{color}'}}\n")).unwrap();
        assert!(matches!(store.read(), Err(Error::Yaml(_))), "{color}");
    }
}
