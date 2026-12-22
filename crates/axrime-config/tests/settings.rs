use std::fs;

use axrime_config::{
    Appearance, CandidateLayout, Error, NumberAlignment, Settings, SettingsStore, Theme,
};
use axrime_core::{Engine, KeyEvent, PersonalDictionary, PinyinDictionary};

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
        background: Some("#112233".to_owned().try_into().unwrap()),
        highlight: Some("#22CCFF".to_owned().try_into().unwrap()),
    };
    let saved = store.update(3, Some(5), Some((custom, defaults))).unwrap();
    assert_eq!(saved.input.candidate_count, 3);
    assert_eq!(saved.appearance, custom);
    assert_eq!(store.read().unwrap(), saved);
    let source = fs::read_to_string(&path).unwrap();
    for line in [
        "# Keep",
        "extra: true # Keep",
        "plugin: other",
        "number_alignment: top",
    ] {
        assert!(source.contains(line), "{source}");
    }
    assert!(matches!(
        store.update(2, Some(3), Some((defaults, defaults))),
        Err(Error::AppearanceConflict)
    ));
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    assert_eq!(
        store
            .update(3, Some(3), Some((defaults, custom)))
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
