//! On-demand loopback server for the AxRime browser settings page.

#![forbid(unsafe_code)]

use std::io;
use std::net::Ipv4Addr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axrime_config::{
    Appearance, Error as ConfigError, PinyinLayout, Settings, SettingsMergePreview, SettingsStore,
};
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::{
    Json, Router,
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::time::{self, Instant};
use tower_http::services::{ServeDir, ServeFile};

mod dictionary;
mod learning;
mod personal;

struct Server {
    store: SettingsStore,
    host: HeaderValue,
    origin: HeaderValue,
    authorization: HeaderValue,
    activity: watch::Sender<Option<Instant>>,
}

const IDLE_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const CONFIG_BACKUP_LIMIT: usize = 64 * 1024;

/// Open a session in the system browser and serve it until the session ends.
pub fn open_browser(store: SettingsStore, assets: &Path) -> io::Result<()> {
    serve(store, assets, |url| open::that_detached(url))
}

/// Serve a built settings page on an OS-assigned loopback port.
/// Stops on completion, inactivity, or Ctrl+C.
pub fn serve(
    store: SettingsStore,
    assets: &Path,
    on_started: impl FnOnce(&str) -> io::Result<()>,
) -> io::Result<()> {
    if !assets.join("index.html").is_file() || !assets.join("assets").is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "missing built settings page in {}; run `npm --prefix apps/settings ci` and `npm --prefix apps/settings run build`",
                assets.display()
            ),
        ));
    }
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|error| io::Error::other(error.to_string()))?;
    let token = format!("{:032x}", u128::from_ne_bytes(bytes));
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
            let address = listener.local_addr()?;
            let origin = format!("http://{address}");
            let (activity, updates) = watch::channel(Some(Instant::now()));
            let state = Arc::new(Server {
                store,
                host: address.to_string().parse().expect("socket address header"),
                origin: origin.parse().expect("loopback origin header"),
                authorization: format!("Bearer {token}").parse().expect("hex token header"),
                activity,
            });
            let app = router(state, assets);
            on_started(&format!("{origin}/#token={token}"))?;
            axum::serve(listener, app)
                .with_graceful_shutdown(shutdown(updates))
                .await
        })
}

async fn shutdown(updates: watch::Receiver<Option<Instant>>) {
    tokio::select! {
        () = wait_for_end(updates, IDLE_TIMEOUT) => {}
        _ = tokio::signal::ctrl_c() => {}
    }
}

async fn wait_for_end(mut updates: watch::Receiver<Option<Instant>>, idle: Duration) {
    loop {
        let Some(last) = *updates.borrow_and_update() else {
            return;
        };
        tokio::select! {
            () = time::sleep_until(last + idle) => {
                if !updates.has_changed().unwrap_or(false) {
                    return;
                }
            }
            result = updates.changed() => {
                if result.is_err() {
                    return;
                }
            }
        }
    }
}

fn router(state: Arc<Server>, assets: &Path) -> Router {
    let api = Router::new()
        .merge(dictionary::routes())
        .merge(learning::routes())
        .merge(personal::routes())
        .route("/config", get(get_config).put(update_config))
        .route("/config/export", get(export_config))
        .route(
            "/config/import",
            post(preview_config_import).layer(DefaultBodyLimit::max(CONFIG_BACKUP_LIMIT)),
        )
        .route(
            "/config/merge/preview",
            post(preview_config_merge).layer(DefaultBodyLimit::max(CONFIG_BACKUP_LIMIT)),
        )
        .route("/schema", get(get_schema))
        .route("/activity", post(|| async { StatusCode::NO_CONTENT }))
        .route("/finish", post(finish))
        .layer(DefaultBodyLimit::max(4096))
        .layer(middleware::from_fn_with_state(state.clone(), authorize));
    Router::new()
        .route_service("/", ServeFile::new(assets.join("index.html")))
        .nest_service(
            "/assets",
            ServeDir::new(assets.join("assets")).append_index_html_on_directories(false),
        )
        .nest("/api", api)
        .layer(middleware::from_fn_with_state(state.clone(), local_request))
        .with_state(state)
}

async fn local_request(State(state): State<Arc<Server>>, request: Request, next: Next) -> Response {
    if request.headers().get(header::HOST) != Some(&state.host) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'",
        ),
    );
    response
}

async fn authorize(State(state): State<Arc<Server>>, request: Request, next: Next) -> Response {
    let headers = request.headers();
    if headers.get(header::AUTHORIZATION) != Some(&state.authorization) {
        return ApiError {
            status: StatusCode::UNAUTHORIZED,
            kind: "unauthorized",
            detail: "Open the full settings URL printed by AxRime.".into(),
        }
        .into_response();
    }
    if matches!(*request.method(), Method::PUT | Method::POST)
        && headers.get(header::ORIGIN) != Some(&state.origin)
    {
        return ApiError {
            status: StatusCode::FORBIDDEN,
            kind: "origin",
            detail: "Use the AxRime browser page to change the settings session.".into(),
        }
        .into_response();
    }
    let active = state.activity.send_if_modified(|last| {
        if last.is_none() {
            return false;
        }
        *last = Some(Instant::now());
        true
    });
    if !active {
        return StatusCode::GONE.into_response();
    }
    next.run(request).await
}

async fn finish(State(state): State<Arc<Server>>) -> StatusCode {
    state.activity.send_replace(None);
    StatusCode::NO_CONTENT
}

#[derive(Serialize)]
struct SettingsSnapshot {
    config: Settings,
    path: String,
    can_manage_pinyin_dictionary: bool,
    can_manage_user_dictionaries: bool,
    show_candidate_pager: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Update {
    candidate_count: usize,
    expected_count: usize,
    appearance: Option<AppearanceUpdate>,
    learning: Option<LearningUpdate>,
    pinyin_layout: Option<PinyinLayoutUpdate>,
}

#[derive(Deserialize)]
struct PinyinLayoutUpdate {
    value: PinyinLayout,
    expected: PinyinLayout,
}

#[derive(Deserialize)]
struct LearningUpdate {
    value: bool,
    expected: bool,
}

#[derive(Deserialize)]
struct AppearanceUpdate {
    value: Appearance,
    expected: Appearance,
}

async fn get_schema() -> Json<Value> {
    Json(Settings::schema().into())
}

async fn get_config(State(state): State<Arc<Server>>) -> Result<Json<SettingsSnapshot>, ApiError> {
    config_io(move || {
        Ok(SettingsSnapshot {
            config: state.store.read()?,
            path: state.store.path().display().to_string(),
            can_manage_pinyin_dictionary: cfg!(target_os = "macos"),
            can_manage_user_dictionaries: cfg!(any(
                target_os = "macos",
                target_os = "linux",
                target_os = "windows"
            )),
            show_candidate_pager: !cfg!(target_os = "macos"),
        })
    })
    .await
    .map(Json)
}

async fn export_config(State(state): State<Arc<Server>>) -> Result<impl IntoResponse, ApiError> {
    let yaml = config_io(move || state.store.read()?.to_yaml()).await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/yaml; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=AxRime-settings.yaml",
            ),
        ],
        yaml,
    ))
}

async fn preview_config_import(source: String) -> Result<Json<Settings>, ApiError> {
    Settings::from_backup_yaml(&source)
        .map(Json)
        .map_err(invalid_backup)
}

async fn preview_config_merge(source: String) -> Result<Json<SettingsMergePreview>, ApiError> {
    Settings::preview_merge_yaml(&source)
        .map(Json)
        .map_err(invalid_backup)
}

fn invalid_backup(error: ConfigError) -> ApiError {
    ApiError {
        status: StatusCode::UNPROCESSABLE_ENTITY,
        kind: "invalid_backup",
        detail: error.to_string(),
    }
}

async fn update_config(
    State(state): State<Arc<Server>>,
    Json(update): Json<Update>,
) -> Result<Json<Settings>, ApiError> {
    config_io(move || {
        state.store.update_with_input(
            update.candidate_count,
            Some(update.expected_count),
            update
                .appearance
                .map(|appearance| (appearance.value, appearance.expected)),
            update
                .learning
                .map(|learning| (learning.value, learning.expected)),
            update
                .pinyin_layout
                .map(|layout| (layout.value, layout.expected)),
        )
    })
    .await
    .map(Json)
}

async fn config_io<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, ConfigError> + Send + 'static,
) -> Result<T, ApiError> {
    blocking(move || task().map_err(Into::into)).await
}

async fn blocking<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, ApiError> + Send + 'static,
) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(task)
        .await
        .map_err(|error| ApiError {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            kind: "runtime",
            detail: error.to_string(),
        })?
}

struct ApiError {
    status: StatusCode,
    kind: &'static str,
    detail: String,
}

impl From<ConfigError> for ApiError {
    fn from(error: ConfigError) -> Self {
        let (status, kind) = match error {
            ConfigError::Conflict(_)
            | ConfigError::AppearanceConflict
            | ConfigError::PinyinLayoutConflict => (StatusCode::CONFLICT, "conflict"),
            ConfigError::PersonalDictionaryConflict => (StatusCode::CONFLICT, "conflict"),
            ConfigError::LearningConflict => (StatusCode::CONFLICT, "conflict"),
            ConfigError::Learning(_) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_learned_frequencies",
            ),
            ConfigError::LearningSyncYaml(_)
            | ConfigError::LearningSyncVersion(_)
            | ConfigError::LearningSyncHistory => {
                (StatusCode::UNPROCESSABLE_ENTITY, "invalid_learning_sync")
            }
            ConfigError::PersonalDictionary(_) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_personal_dictionary",
            ),
            ConfigError::PersonalSyncYaml(_)
            | ConfigError::PersonalSyncVersion(_)
            | ConfigError::PersonalSyncHistory => {
                (StatusCode::UNPROCESSABLE_ENTITY, "invalid_personal_sync")
            }
            ConfigError::CandidateCount(_) => (StatusCode::UNPROCESSABLE_ENTITY, "candidate_count"),
            _ => (StatusCode::INTERNAL_SERVER_ERROR, "config"),
        };
        Self {
            status,
            kind,
            detail: error.to_string(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(json!({ "kind": self.kind, "detail": self.detail })),
        )
            .into_response()
    }
}

#[cfg(test)]
mod tests;
