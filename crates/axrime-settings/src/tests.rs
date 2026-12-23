use super::*;
use axum::body::{Body, to_bytes};
use tower::ServiceExt;

const HOST: &str = "127.0.0.1:40000";
const ORIGIN: &str = "http://127.0.0.1:40000";
const AUTHORIZATION: &str = "Bearer test-token";

fn test_router(dir: &Path) -> Router {
    test_session(dir).0
}

fn test_session(dir: &Path) -> (Router, watch::Receiver<Option<Instant>>) {
    let (activity, updates) = watch::channel(Some(Instant::now()));
    let app = router(
        Arc::new(Server {
            store: SettingsStore::new(dir.join("config.yaml")),
            host: HeaderValue::from_static(HOST),
            origin: HeaderValue::from_static(ORIGIN),
            authorization: HeaderValue::from_static(AUTHORIZATION),
            activity,
        }),
        dir,
    );
    (app, updates)
}

#[tokio::test(start_paused = true)]
async fn editing_extends_the_session_and_idle_settings_expire() {
    let dir = tempfile::tempdir().unwrap();
    let (app, updates) = test_session(dir.path());
    let end = tokio::spawn(wait_for_end(updates, IDLE_TIMEOUT));
    let before_timeout = IDLE_TIMEOUT - Duration::from_secs(1);
    time::advance(before_timeout).await;
    let response = app
        .clone()
        .oneshot(post_request("/api/activity", ORIGIN))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    time::advance(before_timeout).await;
    assert!(!end.is_finished());
    time::advance(Duration::from_secs(1)).await;
    end.await.unwrap();
}

#[tokio::test]
async fn only_the_settings_page_can_end_the_session() {
    let dir = tempfile::tempdir().unwrap();
    let (app, mut updates) = test_session(dir.path());
    let response = app
        .clone()
        .oneshot(post_request("/api/finish", "https://example.test"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(!updates.has_changed().unwrap());

    let response = app
        .clone()
        .oneshot(post_request("/api/finish", ORIGIN))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert!(updates.borrow_and_update().is_none());
    let response = app
        .oneshot(post_request("/api/activity", ORIGIN))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::GONE);
}

fn post_request(path: &str, origin: &str) -> Request {
    Request::builder()
        .method(Method::POST)
        .uri(path)
        .header(header::HOST, HOST)
        .header(header::AUTHORIZATION, AUTHORIZATION)
        .header(header::ORIGIN, origin)
        .body(Body::empty())
        .unwrap()
}

#[tokio::test]
async fn config_api_requires_the_printed_url_token_and_local_save_origin() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_router(dir.path());
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/config")
                .header(header::HOST, HOST)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let response = app.oneshot(update(2, 5, None)).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(!dir.path().join("config.yaml").exists());
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
#[tokio::test]
async fn config_api_exposes_user_dictionaries_on_linux_and_windows() {
    let dir = tempfile::tempdir().unwrap();
    let response = test_router(dir.path())
        .oneshot(
            Request::builder()
                .uri("/api/config")
                .header(header::HOST, HOST)
                .header(header::AUTHORIZATION, AUTHORIZATION)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    let snapshot: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(snapshot["can_manage_user_dictionaries"], true);
    assert_eq!(snapshot["can_manage_pinyin_dictionary"], false);
}

#[tokio::test]
async fn browser_saves_valid_config_and_detects_a_stale_draft() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_router(dir.path());
    let response = app
        .clone()
        .oneshot(update(2, 5, Some(ORIGIN)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    let saved: Settings = serde_json::from_slice(&body).unwrap();
    assert_eq!(saved.input.candidate_count, 2);

    let response = app
        .clone()
        .oneshot(update(3, 5, Some(ORIGIN)))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap()["kind"],
        "conflict"
    );

    let response = app.oneshot(update(10, 2, Some(ORIGIN))).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let store = SettingsStore::new(dir.path().join("config.yaml"));
    assert_eq!(store.read().unwrap(), saved);
}

#[tokio::test]
async fn settings_backup_round_trips_through_a_draft_and_save() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("config.yaml");
    let original = "version: 1\ninput:\n  candidate_count: 2\n  pinyin_layout: flypy\nappearance:\n  layout: horizontal\n  number_alignment: bottom\n  background: '#123456'\nprivate_extension: true\n";
    std::fs::write(&target, original).unwrap();
    let app = test_router(dir.path());
    let snapshot = SettingsStore::new(target.clone()).read().unwrap();
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/config/export")
                .header(header::HOST, HOST)
                .header(header::AUTHORIZATION, AUTHORIZATION)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "application/yaml; charset=utf-8"
    );
    let backup = to_bytes(response.into_body(), CONFIG_BACKUP_LIMIT)
        .await
        .unwrap();
    assert!(
        !std::str::from_utf8(&backup)
            .unwrap()
            .contains("private_extension")
    );

    let target_config = "# Keep this comment\nversion: 1\nfuture_option: true\n";
    std::fs::write(&target, target_config).unwrap();
    let response = app.clone().oneshot(import(backup, ORIGIN)).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(std::fs::read_to_string(&target).unwrap(), target_config);
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    let draft: Settings = serde_json::from_slice(&body).unwrap();
    assert_eq!(draft, snapshot);

    let saved = Settings::default();
    assert_eq!(saved.input.pinyin_layout, axrime_config::PinyinLayout::Full);
    let request = |value: Value| {
        Request::builder()
            .method(Method::PUT)
            .uri("/api/config")
            .header(header::HOST, HOST)
            .header(header::AUTHORIZATION, AUTHORIZATION)
            .header(header::ORIGIN, ORIGIN)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(value.to_string()))
            .unwrap()
    };
    let response = app.clone().oneshot(request(json!({
        "candidateCount": draft.input.candidate_count,
        "expectedCount": saved.input.candidate_count,
        "appearance": { "value": draft.appearance, "expected": saved.appearance },
        "pinyinLayout": { "value": draft.input.pinyin_layout, "expected": saved.input.pinyin_layout },
    }))).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let contents = std::fs::read_to_string(&target).unwrap();
    assert!(contents.contains("# Keep this comment"));
    assert!(contents.contains("future_option: true"));
    assert!(contents.contains("number_alignment: bottom"));
    assert!(contents.contains("pinyin_layout: flypy"));
    assert_eq!(SettingsStore::new(target.clone()).read().unwrap(), snapshot);

    let response = app
        .oneshot(request(json!({
            "candidateCount": 3,
            "expectedCount": draft.input.candidate_count,
            "pinyinLayout": { "value": "full", "expected": "full" },
        })))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    assert_eq!(std::fs::read_to_string(target).unwrap(), contents);
}

#[tokio::test]
async fn rejects_invalid_settings_backups_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_router(dir.path());
    for path in ["/api/config/import", "/api/config/merge/preview"] {
        let import = |body, origin| dictionary_request(Method::POST, path, body, origin);
        for yaml in [
            "version: 1\nname: another_file\n",
            "version: 2\ninput: {}\n",
            "version: 1\ninput: {candidate_count: 10}\n",
            "version: 1\nappearance: { background: broken }\n",
            "version: 1\nappearance: { number_alignment: unknown }\n",
            "version: 1\ninput: [",
        ] {
            let response = app
                .clone()
                .oneshot(import(Body::from(yaml), ORIGIN))
                .await
                .unwrap();
            assert_eq!(
                response.status(),
                StatusCode::UNPROCESSABLE_ENTITY,
                "{yaml}"
            );
        }
        let padded = format!("version: 1\ninput: {{}}\n# {}\n", "a".repeat(8 * 1024));
        let response = app
            .clone()
            .oneshot(import(Body::from(padded), ORIGIN))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let response = app
            .clone()
            .oneshot(import(
                Body::from(" ".repeat(CONFIG_BACKUP_LIMIT + 1)),
                ORIGIN,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
        let response = app
            .clone()
            .oneshot(import(
                Body::from("version: 1\ninput: {}\n"),
                "https://example.test",
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }
    assert!(!dir.path().join("config.yaml").exists());
}

#[tokio::test]
async fn settings_merge_preview_lists_explicit_values_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("config.yaml");
    let local = "# Keep local options\nversion: 1\ninput: {candidate_count: 8, pinyin_layout: flypy}\nappearance: {background: '#123456'}\n";
    std::fs::write(&target, local).unwrap();
    let source = "version: 1\ninput: {learn_from_selection: false, future_key: true}\nappearance: {background: null, layout: horizontal, font_family: Hiragino Sans GB}\n";
    let response = test_router(dir.path())
        .oneshot(dictionary_request(
            Method::POST,
            "/api/config/merge/preview",
            source,
            ORIGIN,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), CONFIG_BACKUP_LIMIT)
        .await
        .unwrap();
    let preview: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        preview["fields"],
        json!([
            "learn_from_selection",
            "layout",
            "font_family",
            "background"
        ])
    );
    assert_eq!(preview["incoming"]["input"]["learn_from_selection"], false);
    assert_eq!(preview["incoming"]["appearance"]["layout"], "horizontal");
    assert_eq!(
        preview["incoming"]["appearance"]["font_family"],
        "Hiragino Sans GB"
    );
    assert_eq!(preview["incoming"]["appearance"]["background"], Value::Null);
    assert_eq!(std::fs::read_to_string(target).unwrap(), local);
}

fn import(body: impl Into<Body>, origin: &str) -> Request {
    Request::builder()
        .method(Method::POST)
        .uri("/api/config/import")
        .header(header::HOST, HOST)
        .header(header::AUTHORIZATION, AUTHORIZATION)
        .header(header::ORIGIN, origin)
        .header(header::CONTENT_TYPE, "application/yaml")
        .body(body.into())
        .unwrap()
}

#[tokio::test]
async fn pinyin_dictionary_import_export_and_reset_preserve_the_selected_source() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_router(dir.path());
    let store = SettingsStore::new(dir.path().join("config.yaml"));
    let legacy = store.pinyin_dictionary_path();
    let dictionary = store.compiled_pinyin_dictionary_path();
    let index = legacy.with_extension("yaml.axidx");
    let header = "---\nname: local\nversion: '1'\n...\n";
    let source = format!("{header}星河\txing he\t50\n");
    let import_path = "/api/dictionary/pinyin/import";
    let export_path = "/api/dictionary/pinyin/export";
    let reset_path = "/api/dictionary/pinyin/reset";

    let response = app
        .clone()
        .oneshot(dictionary_request(
            Method::POST,
            import_path,
            source.clone(),
            "https://example.test",
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(!dictionary.exists());

    // Older profiles can upgrade without reimporting the YAML or its derived index.
    let older = format!("{header}银河\tyin he\t50\n");
    std::fs::write(&legacy, &older).unwrap();
    axrime_core::PinyinDictionary::load_cached(&legacy).unwrap();
    assert!(index.exists());
    store.migrate_pinyin_dictionary().unwrap();
    assert_eq!(
        axrime_core::PinyinDictionary::compiled_yaml(&dictionary).unwrap(),
        older
    );

    let response = app
        .clone()
        .oneshot(dictionary_request(
            Method::POST,
            import_path,
            source.clone(),
            ORIGIN,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        axrime_core::PinyinDictionary::load(&dictionary)
            .unwrap()
            .name(),
        "local"
    );
    let compiled = std::fs::read(&dictionary).unwrap();
    store.migrate_pinyin_dictionary().unwrap();

    for invalid in [header.to_owned(), format!("{header}星河\tXING HE\t50\n")] {
        let response = app
            .clone()
            .oneshot(dictionary_request(
                Method::POST,
                import_path,
                invalid,
                ORIGIN,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(std::fs::read_to_string(&legacy).unwrap(), older);
        assert_eq!(std::fs::read(&dictionary).unwrap(), compiled);
    }

    let response = app
        .clone()
        .oneshot(dictionary_request(
            Method::GET,
            export_path,
            Body::empty(),
            ORIGIN,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let exported = to_bytes(response.into_body(), 4096).await.unwrap();
    assert_eq!(exported.as_ref(), source.as_bytes());

    for _ in 0..2 {
        let response = app
            .clone()
            .oneshot(post_request(reset_path, ORIGIN))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&body).unwrap()["custom"],
            false
        );
    }
    assert!(!dictionary.exists());
    assert!(!legacy.exists());
    assert!(!index.exists());

    let response = app
        .oneshot(dictionary_request(
            Method::POST,
            import_path,
            exported,
            ORIGIN,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        axrime_core::PinyinDictionary::compiled_yaml(&dictionary).unwrap(),
        source
    );
    assert!(!legacy.exists());
}

#[tokio::test]
async fn pinyin_tables_import_together_and_preserve_the_previous_dictionary_on_error() {
    use axrime_core::{Engine, KeyEvent, KeyOutcome, PinyinDictionary};

    let dir = tempfile::tempdir().unwrap();
    let app = test_router(dir.path());
    let store = SettingsStore::new(dir.path().join("config.yaml"));
    let path = store.compiled_pinyin_dictionary_path();
    let main = concat!(
        "name: main\nversion: '1'\nimport_tables: [cn/base, ext]\n...\n",
        "星河\txing he\t40\n",
    );
    let base = concat!(
        "name: base\nversion: '1'\ncolumns: [code, text, weight, comment]\n...\n",
        "xing he\t星河\t900\tduplicate\nxing he\t星合\t60\n",
    );
    let ext = concat!(
        "name: extra\nversion: '1'\nuse_preset_vocabulary: true\n...\n",
        "银河\tyin he\t20\n星禾\txing he\t10\n跳过\tT2\t2\n跳过这个\n",
    );
    let upload = |tables: &[(&str, &str)]| {
        let body: Vec<_> = tables
            .iter()
            .map(|(file, source)| serde_json::json!({ "file": file, "source": source }))
            .collect();
        let mut request = dictionary_request(
            Method::POST,
            "/api/dictionary/pinyin/import-tables",
            serde_json::to_vec(&body).unwrap(),
            ORIGIN,
        );
        request.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        request
    };
    let response = app
        .clone()
        .oneshot(upload(&[
            ("ext.dict.yaml", ext),
            ("base.dict.yaml", base),
            ("main.dict.yaml", main),
        ]))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap(),
        serde_json::json!({ "skipped_rows": 2, "generation_tables": 1 })
    );
    let compiled = std::fs::read(&path).unwrap();
    let cycle = "name: ext\nversion: '1'\nimport_tables: [main]\n...\n";
    for (files, expected) in [
        (vec![("main.dict.yaml", main)], "cn/base.dict.yaml"),
        (
            vec![
                ("main.dict.yaml", main),
                ("base.dict.yaml", base),
                ("ext.dict.yaml", cycle),
            ],
            "circular import_tables",
        ),
        (
            vec![
                ("main.dict.yaml", main),
                ("base.dict.yaml", base),
                ("base.dict.yaml", base),
            ],
            "duplicate dictionary file",
        ),
    ] {
        let response = app.clone().oneshot(upload(&files)).await.unwrap();
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        assert!(String::from_utf8_lossy(&body).contains(expected));
        assert_eq!(std::fs::read(&path).unwrap(), compiled);
    }

    let replay = |dictionary: PinyinDictionary| {
        assert_eq!(dictionary.name(), "main");
        let engine = Engine::new_pinyin(dictionary, 2).unwrap();
        let mut session = engine.new_session();
        for ch in "xinghe".chars() {
            session.process_key(KeyEvent::Char(ch));
        }
        let view = session.view();
        assert_eq!(view.preedit, "xinghe");
        let page = view.page.unwrap();
        assert_eq!(
            page.candidates
                .iter()
                .map(|candidate| candidate.text.as_ref())
                .collect::<Vec<_>>(),
            ["星合", "星河"]
        );
        assert!(
            page.candidates
                .iter()
                .all(|candidate| candidate.input_range == (0..6))
        );
        session.process_key(KeyEvent::PageDown);
        let view = session.view();
        assert_eq!(view.page.unwrap().candidates[0].text.as_ref(), "星禾");
        assert_eq!(
            session.process_key(KeyEvent::Char('1')),
            KeyOutcome::Commit("星禾".into())
        );
        assert!(session.view().preedit.is_empty());
        for ch in "yinhe".chars() {
            session.process_key(KeyEvent::Char(ch));
        }
        assert_eq!(
            session.process_key(KeyEvent::Space),
            KeyOutcome::Commit("银河".into())
        );
    };
    replay(PinyinDictionary::load(&path).unwrap());

    let response = app
        .clone()
        .oneshot(dictionary_request(
            Method::GET,
            "/api/dictionary/pinyin/export",
            Body::empty(),
            ORIGIN,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    let yaml = std::str::from_utf8(&body).unwrap();
    assert!(!yaml.contains("import_tables"));
    let response = app
        .oneshot(upload(&[("export.dict.yaml", yaml)]))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    replay(PinyinDictionary::load(&path).unwrap());
}

fn dictionary_request(method: Method, path: &str, body: impl Into<Body>, origin: &str) -> Request {
    Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, HOST)
        .header(header::AUTHORIZATION, AUTHORIZATION)
        .header(header::ORIGIN, origin)
        .header(header::CONTENT_TYPE, "application/yaml")
        .body(body.into())
        .unwrap()
}

#[tokio::test]
async fn personal_dictionary_round_trip_deduplicates_and_detects_stale_deletions() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_router(dir.path());
    let backup =
        "version: 1\nentries:\n- {text: 星河, code: xing he}\n- {text: 星河, code: xing he}\n";
    let response = app
        .clone()
        .oneshot(dictionary_request(
            Method::POST,
            "/api/dictionary/personal/import",
            backup,
            ORIGIN,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    let words: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(words["entries"].as_array().unwrap().len(), 1);

    let empty = json!({"version": 1, "entries": []});
    let response = app
        .clone()
        .oneshot(save_personal(words.clone(), empty.clone()))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let response = app
        .clone()
        .oneshot(save_personal(empty.clone(), empty.clone()))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);

    let response = test_router(dir.path())
        .oneshot(dictionary_request(
            Method::GET,
            "/api/dictionary/personal/export",
            Body::empty(),
            ORIGIN,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let exported = to_bytes(response.into_body(), 4096).await.unwrap();
    let restored =
        axrime_core::PersonalDictionary::parse(std::str::from_utf8(&exported).unwrap()).unwrap();
    assert_eq!(serde_json::to_value(restored).unwrap(), words);

    let response = app
        .clone()
        .oneshot(save_personal(empty.clone(), words))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let store = SettingsStore::new(dir.path().join("config.yaml"));
    assert_eq!(
        serde_json::to_value(store.personal_dictionary().unwrap()).unwrap(),
        empty
    );
}

#[tokio::test]
async fn learned_sync_previews_counts_and_detects_an_edit_before_confirmation() {
    use axrime_core::LearnedFrequencies;

    let dir = tempfile::tempdir().unwrap();
    let remote_dir = tempfile::tempdir().unwrap();
    let app = test_router(dir.path());
    let remote = SettingsStore::new(remote_dir.path().join("config.yaml"));
    let local = SettingsStore::new(dir.path().join("config.yaml"));
    let word = "version: 1\nentries:\n- {text: 妮, code: ni, count: 3}\n";
    let frequencies = LearnedFrequencies::parse(word).unwrap();
    remote
        .update_learned_frequencies(frequencies.clone(), LearnedFrequencies::default())
        .unwrap();
    let response = test_router(remote_dir.path())
        .oneshot(post_request("/api/dictionary/learning/sync/export", ORIGIN))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CONTENT_DISPOSITION],
        "attachment; filename=AxRime-learning-sync.yaml"
    );
    let source =
        String::from_utf8(to_bytes(response.into_body(), 4096).await.unwrap().to_vec()).unwrap();
    let preview_request = || {
        dictionary_request(
            Method::POST,
            "/api/dictionary/learning/sync/preview",
            source.clone(),
            ORIGIN,
        )
    };
    let apply_request = |revision: &Value| {
        Request::builder()
            .method(Method::POST)
            .uri("/api/dictionary/learning/sync/apply")
            .header(header::HOST, HOST)
            .header(header::AUTHORIZATION, AUTHORIZATION)
            .header(header::ORIGIN, ORIGIN)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({"source": source, "revision": revision}).to_string(),
            ))
            .unwrap()
    };

    let reply = app.clone().oneshot(preview_request()).await.unwrap();
    assert_eq!(reply.status(), StatusCode::OK);
    let preview: Value =
        serde_json::from_slice(&to_bytes(reply.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(
        preview["changes"],
        json!([{"text":"妮", "code":"ni", "before":0, "after":3}])
    );
    assert!(!local.learned_database_path().exists());

    local
        .update_learned_frequencies(frequencies, LearnedFrequencies::default())
        .unwrap();
    let reply = app
        .clone()
        .oneshot(apply_request(&preview["revision"]))
        .await
        .unwrap();
    assert_eq!(reply.status(), StatusCode::CONFLICT);
    let reply = app.clone().oneshot(preview_request()).await.unwrap();
    assert_eq!(reply.status(), StatusCode::OK);
    let preview: Value =
        serde_json::from_slice(&to_bytes(reply.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(preview["changes"][0]["after"], 6);
    let reply = app
        .oneshot(apply_request(&preview["revision"]))
        .await
        .unwrap();
    assert_eq!(reply.status(), StatusCode::OK);
    assert_eq!(local.learned_frequencies().unwrap().count("妮", "ni"), 6);
}

#[tokio::test]
async fn personal_sync_routes_preview_removals_before_applying() {
    let dir = tempfile::tempdir().unwrap();
    let remote_dir = tempfile::tempdir().unwrap();
    let app = test_router(dir.path());
    let remote_app = test_router(remote_dir.path());
    let store = SettingsStore::new(dir.path().join("config.yaml"));
    let remote = SettingsStore::new(remote_dir.path().join("config.yaml"));
    store.record_personal_phrase("旧词", "jiu ci").unwrap();
    let seed = store.export_personal_sync().unwrap();
    let preview = remote.preview_personal_sync(&seed).unwrap();
    remote
        .apply_personal_sync(&seed, &preview.revision)
        .unwrap();
    remote.remove_user_candidate("旧词", "jiu ci").unwrap();
    remote.record_personal_phrase("新词", "xin ci").unwrap();

    let exported = remote_app
        .oneshot(post_request("/api/dictionary/personal/sync/export", ORIGIN))
        .await
        .unwrap();
    assert_eq!(exported.status(), StatusCode::OK);
    assert_eq!(
        exported.headers()[header::CONTENT_DISPOSITION],
        "attachment; filename=AxRime-personal-sync.yaml"
    );
    let source =
        String::from_utf8(to_bytes(exported.into_body(), 4096).await.unwrap().to_vec()).unwrap();
    let original = std::fs::read(store.personal_dictionary_path()).unwrap();
    let preview = app
        .clone()
        .oneshot(dictionary_request(
            Method::POST,
            "/api/dictionary/personal/sync/preview",
            source.clone(),
            ORIGIN,
        ))
        .await
        .unwrap();
    assert_eq!(preview.status(), StatusCode::OK);
    let preview: Value =
        serde_json::from_slice(&to_bytes(preview.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(
        preview["added"]["entries"],
        json!([{"text":"新词", "code":"xin ci"}])
    );
    assert_eq!(
        preview["removed"]["entries"],
        json!([{"text":"旧词", "code":"jiu ci"}])
    );
    assert_eq!(
        std::fs::read(store.personal_dictionary_path()).unwrap(),
        original
    );

    let apply = |origin| {
        Request::builder()
            .method(Method::POST)
            .uri("/api/dictionary/personal/sync/apply")
            .header(header::HOST, HOST)
            .header(header::ORIGIN, origin)
            .header(header::AUTHORIZATION, AUTHORIZATION)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "source": source, "revision": preview["revision"] }).to_string(),
            ))
            .unwrap()
    };
    assert_eq!(
        app.clone()
            .oneshot(apply("https://example.test"))
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    let reply = app.clone().oneshot(apply(ORIGIN)).await.unwrap();
    assert_eq!(reply.status(), StatusCode::OK);
    let merged: Value =
        serde_json::from_slice(&to_bytes(reply.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(merged, preview["added"]);
    assert_eq!(
        app.oneshot(apply(ORIGIN)).await.unwrap().status(),
        StatusCode::CONFLICT
    );
}

#[tokio::test]
async fn imports_a_rime_export_into_the_personal_dictionary_draft() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_router(dir.path());
    let source = concat!(
        "\u{feff}# Rime user dictionary export\r\n",
        "#@/db_name\tnames_smoke\r\n",
        "章易诺\tzhang yi nuo\t1\r\n",
        "章易诺\tzhang  yi nuo \t2\r\n",
        "词条\tci tiao\t0\r\n",
        "已删除\tyi shan chu\t-1\r\n",
        "坏行\t*\t5\r\n",
    );
    let endpoint = "/api/dictionary/personal/import-rime";
    let store = SettingsStore::new(dir.path().join("config.yaml"));
    let saved = json!({"version": 1, "entries": [{"text": "星河", "code": "xing he"}]});
    let empty = json!({"version": 1, "entries": []});
    let reply = app
        .clone()
        .oneshot(save_personal(saved.clone(), empty))
        .await
        .unwrap();
    assert_eq!(reply.status(), StatusCode::OK);
    for _ in 0..2 {
        let reply = app
            .clone()
            .oneshot(dictionary_request(Method::POST, endpoint, source, ORIGIN))
            .await
            .unwrap();
        assert_eq!(reply.status(), StatusCode::OK);
        let preview: Value =
            serde_json::from_slice(&to_bytes(reply.into_body(), 4096).await.unwrap()).unwrap();
        assert_eq!(
            preview,
            json!({
                "dictionary": {
                    "version": 1,
                    "entries": [
                        {"text": "章易诺", "code": "zhang yi nuo"},
                        {"text": "词条", "code": "ci tiao"}
                    ]
                },
                "skipped_lines": [6, 7]
            })
        );
        assert_eq!(
            serde_json::to_value(store.personal_dictionary().unwrap()).unwrap(),
            saved
        );
    }

    let wrong_format = "# Rime user dictionary snapshot\nzhang yi nuo \t章易诺\tc=1\n";
    let reply = app
        .clone()
        .oneshot(dictionary_request(
            Method::POST,
            endpoint,
            wrong_format,
            ORIGIN,
        ))
        .await
        .unwrap();
    assert_eq!(reply.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        serde_json::to_value(store.personal_dictionary().unwrap()).unwrap(),
        saved
    );

    let mut merged =
        serde_json::from_value::<axrime_core::PersonalDictionary>(saved.clone()).unwrap();
    let preview = app
        .clone()
        .oneshot(dictionary_request(Method::POST, endpoint, source, ORIGIN))
        .await
        .unwrap();
    let body: Value =
        serde_json::from_slice(&to_bytes(preview.into_body(), 4096).await.unwrap()).unwrap();
    for entry in body["dictionary"]["entries"].as_array().unwrap() {
        merged
            .insert(
                entry["text"].as_str().unwrap(),
                entry["code"].as_str().unwrap(),
            )
            .unwrap();
    }
    let reply = app
        .oneshot(save_personal(serde_json::to_value(&merged).unwrap(), saved))
        .await
        .unwrap();
    assert_eq!(reply.status(), StatusCode::OK);
    let reopened = SettingsStore::new(store.path().to_path_buf());
    let dict = axrime_core::PinyinDictionary::bundled().unwrap();
    let mut session = axrime_core::Engine::new_pinyin(dict, 5)
        .unwrap()
        .with_personal_dictionary(reopened.personal_dictionary().unwrap())
        .unwrap()
        .new_session();
    for key in "zhangyinuo".chars() {
        session.process_key(axrime_core::KeyEvent::Char(key));
    }
    assert_eq!(
        session.process_key(axrime_core::KeyEvent::Space),
        axrime_core::KeyOutcome::Commit("章易诺".into())
    );
}

fn save_personal(dictionary: Value, expected: Value) -> Request {
    Request::builder()
        .method(Method::PUT)
        .uri("/api/dictionary/personal")
        .header(header::HOST, HOST)
        .header(header::ORIGIN, ORIGIN)
        .header(header::AUTHORIZATION, AUTHORIZATION)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({ "dictionary": dictionary, "expected": expected }).to_string(),
        ))
        .unwrap()
}

#[tokio::test]
async fn large_personal_backups_can_be_imported_edited_and_exported() {
    use std::fmt::Write;

    let dir = tempfile::tempdir().unwrap();
    let app = test_router(dir.path());
    let mut backup = String::from("version: 1\nentries:\n");
    for index in 0..20_000 {
        writeln!(
            &mut backup,
            "- {{text: 个人词库导入验收词条{index}, code: ci}}"
        )
        .unwrap();
    }
    assert!(backup.len() > 512 * 1024);
    let response = app
        .clone()
        .oneshot(dictionary_request(
            Method::POST,
            "/api/dictionary/personal/import",
            backup,
            ORIGIN,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let imported = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let words: Value = serde_json::from_slice(&imported).unwrap();
    assert_eq!(words["entries"].as_array().unwrap().len(), 20_000);
    assert!(imported.len() > 1024 * 1024);
    let empty = json!({"version": 1, "entries": []});
    let response = app
        .clone()
        .oneshot(save_personal(words.clone(), empty))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let mut edited = words.clone();
    edited["entries"].as_array_mut().unwrap().remove(0);
    let response = app
        .clone()
        .oneshot(save_personal(edited.clone(), words))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let response = test_router(dir.path())
        .oneshot(dictionary_request(
            Method::GET,
            "/api/dictionary/personal/export",
            Body::empty(),
            ORIGIN,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let exported = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let restored =
        axrime_core::PersonalDictionary::parse(std::str::from_utf8(&exported).unwrap()).unwrap();
    assert_eq!(serde_json::to_value(restored).unwrap(), edited);
}

fn save_learning(frequencies: &Value, expected: &Value) -> Request {
    Request::builder()
        .method(Method::PUT)
        .uri("/api/dictionary/learning")
        .header(header::HOST, HOST)
        .header(header::ORIGIN, ORIGIN)
        .header(header::AUTHORIZATION, AUTHORIZATION)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({ "frequencies": frequencies, "expected": expected }).to_string(),
        ))
        .unwrap()
}

#[tokio::test]
async fn rime_learning_preview_merges_exact_keys_and_updates_candidate_order_on_save() {
    use std::sync::Arc;

    use axrime_core::{Engine, KeyEvent, KeyOutcome, PinyinDictionary};

    let dir = tempfile::tempdir().unwrap();
    let app = test_router(dir.path());
    let store = SettingsStore::new(dir.path().join("config.yaml"));
    let dictionary = PinyinDictionary::parse(concat!(
        "name: migration\nversion: 1\n...\n",
        "实际\tshi ji\t100\n试剂\tshi ji\t60\n世纪\tshi ji\t40\n",
    ))
    .unwrap();
    let engine = Engine::new_pinyin(dictionary, 2).unwrap();
    let replay = |first: &str, second: &str, third: &str| {
        let mut session = engine.new_session();
        session.set_learning(Some(Arc::new(store.learned_frequencies().unwrap())));
        for ch in "shiji".chars() {
            assert_eq!(session.process_key(KeyEvent::Char(ch)), KeyOutcome::Handled);
        }
        assert_eq!(session.view().preedit, "shiji");
        let page = session.view().page.unwrap();
        assert_eq!(page.candidates[0].text.as_ref(), first);
        assert_eq!(page.candidates[1].text.as_ref(), second);
        assert_eq!(session.process_key(KeyEvent::PageDown), KeyOutcome::Handled);
        assert_eq!(
            session.view().page.unwrap().candidates[0].text.as_ref(),
            third
        );
        assert_eq!(session.process_key(KeyEvent::PageUp), KeyOutcome::Handled);
        assert_eq!(
            session.process_key(KeyEvent::Char('1')),
            KeyOutcome::Commit(first.into())
        );
        assert!(session.view().preedit.is_empty());
    };

    let base = json!({ "version": 1, "entries": [
        { "text": "实际", "code": "shi ji", "count": 3 },
        { "text": "试剂", "code": "shi ji", "count": 2 }
    ]});
    let empty = json!({ "version": 1, "entries": [] });
    assert_eq!(
        app.clone()
            .oneshot(save_learning(&base, &empty))
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    replay("实际", "试剂", "世纪");

    let exported = concat!(
        "\u{feff}# Rime user dictionary export\r\n",
        "#@/db_name\tmigration\r\n",
        "世纪\tshi ji\t5\r\n",
        "世纪\tshi  ji \t2\r\n",
        "世纪\tshi jie\t1\r\n",
        "试剂\tshi ji\t1\r\n",
        "候选\thou xuan\t0\r\n",
        "无效\twild*\t9\r\n",
        "已删\tyi shan\t-1\r\n",
    );
    let preview = |source: &str, frequencies: &Value| {
        Request::builder()
            .method(Method::POST)
            .uri("/api/dictionary/learning/import-rime")
            .header(header::HOST, HOST)
            .header(header::ORIGIN, ORIGIN)
            .header(header::AUTHORIZATION, AUTHORIZATION)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({ "source": source, "frequencies": frequencies }).to_string(),
            ))
            .unwrap()
    };
    let response = app.clone().oneshot(preview(exported, &base)).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let draft: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
    let merged = json!({ "version": 1, "entries": [
        { "text": "世纪", "code": "shi ji", "count": 5 },
        { "text": "世纪", "code": "shi jie", "count": 1 },
        { "text": "实际", "code": "shi ji", "count": 3 },
        { "text": "试剂", "code": "shi ji", "count": 2 }
    ]});
    assert_eq!(
        draft,
        json!({
            "frequencies": merged,
            "skipped_lines": [7, 8, 9]
        })
    );
    replay("实际", "试剂", "世纪");
    assert_eq!(
        app.clone()
            .oneshot(save_learning(&draft["frequencies"], &base))
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    replay("世纪", "实际", "试剂");

    let repeated = app
        .clone()
        .oneshot(preview(exported, &merged))
        .await
        .unwrap();
    assert_eq!(repeated.status(), StatusCode::OK);
    let repeated: Value =
        serde_json::from_slice(&to_bytes(repeated.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(repeated, draft);
    let snapshot = "# Rime user dictionary snapshot\nshi ji \t世纪\tc=4\n";
    assert_eq!(
        app.clone()
            .oneshot(preview(snapshot, &merged))
            .await
            .unwrap()
            .status(),
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(
        app.oneshot(save_learning(&base, &base))
            .await
            .unwrap()
            .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        serde_json::to_value(store.learned_frequencies().unwrap()).unwrap(),
        merged
    );
}

#[tokio::test]
async fn learned_frequency_backup_round_trips_and_guards_deletions() {
    let dir = tempfile::tempdir().unwrap();
    let app = test_router(dir.path());
    let path = "/api/dictionary/learning";
    let backup = "version: 1\nentries:\n- {text: 试剂, code: shi ji, count: 3}\n";
    for (source, status) in [
        (backup.to_owned(), StatusCode::OK),
        (
            backup.replace("version: 1", "version: 2"),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            backup.replace("count: 3", "count: 0"),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
        (
            format!("{backup}- {{text: 试剂, code: shi ji, count: 1}}\n"),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ] {
        let response = app
            .clone()
            .oneshot(dictionary_request(
                Method::POST,
                &format!("{path}/import"),
                source,
                ORIGIN,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), status);
    }
    let store = SettingsStore::new(dir.path().join("config.yaml"));
    assert!(!store.learned_database_path().exists());
    let empty = json!({"version": 1, "entries": []});
    let learned =
        json!({"version": 1, "entries": [{"text": "试剂", "code": "shi ji", "count": 3}]});
    for (frequencies, expected, status) in [
        (&learned, &empty, StatusCode::OK),
        (&empty, &empty, StatusCode::CONFLICT),
        (&learned, &learned, StatusCode::OK),
    ] {
        let response = app
            .clone()
            .oneshot(save_learning(frequencies, expected))
            .await
            .unwrap();
        assert_eq!(response.status(), status);
    }
    let response = app
        .clone()
        .oneshot(dictionary_request(
            Method::GET,
            &format!("{path}/export"),
            Body::empty(),
            ORIGIN,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let exported = to_bytes(response.into_body(), 4096).await.unwrap();
    let data =
        axrime_core::LearnedFrequencies::parse(std::str::from_utf8(&exported).unwrap()).unwrap();
    assert_eq!(data.count("试剂", "shi ji"), 3);
    assert_eq!(
        app.oneshot(save_learning(&empty, &learned))
            .await
            .unwrap()
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        store.learned_frequencies().unwrap().count("试剂", "shi ji"),
        0
    );
}

fn update(candidate_count: usize, expected_count: usize, origin: Option<&str>) -> Request {
    let mut request = Request::builder()
        .method(Method::PUT)
        .uri("/api/config")
        .header(header::HOST, HOST)
        .header(header::AUTHORIZATION, AUTHORIZATION)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(origin) = origin {
        request = request.header(header::ORIGIN, origin);
    }
    request
        .body(Body::from(
            json!({ "candidateCount": candidate_count, "expectedCount": expected_count })
                .to_string(),
        ))
        .unwrap()
}
