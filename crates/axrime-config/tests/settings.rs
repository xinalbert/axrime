use std::fs;

use axrime_config::{Error, Settings, SettingsStore};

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
