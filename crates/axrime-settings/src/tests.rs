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
