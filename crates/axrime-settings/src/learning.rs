use std::sync::Arc;

use axrime_config::{Error as ConfigError, LearningSyncPreview, LearningSyncRevision};
use axrime_core::{LearnedFrequencies, RimeLearningImport};
use axum::extract::{DefaultBodyLimit, State};
use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;

use super::{ApiError, Server, config_io};

pub(super) fn routes() -> Router<Arc<Server>> {
    Router::new()
        .route(
            "/dictionary/learning",
            get(read).put(update).layer(DefaultBodyLimit::disable()),
        )
        .route("/dictionary/learning/export", get(export))
        .route(
            "/dictionary/learning/import",
            post(preview_import).layer(DefaultBodyLimit::disable()),
        )
        .route(
            "/dictionary/learning/import-rime",
            post(preview_rime_import).layer(DefaultBodyLimit::disable()),
        )
        .route("/dictionary/learning/sync/export", post(export_sync))
        .route(
            "/dictionary/learning/sync/preview",
            post(preview_sync).layer(DefaultBodyLimit::disable()),
        )
        .route(
            "/dictionary/learning/sync/apply",
            post(apply_sync).layer(DefaultBodyLimit::disable()),
        )
}

#[derive(Deserialize)]
struct Update {
    frequencies: LearnedFrequencies,
    expected: LearnedFrequencies,
}

#[derive(Deserialize)]
struct RimeImport {
    source: String,
    frequencies: LearnedFrequencies,
}

#[derive(Deserialize)]
struct SyncUpdate {
    source: String,
    revision: LearningSyncRevision,
}

async fn read(State(state): State<Arc<Server>>) -> Result<Json<LearnedFrequencies>, ApiError> {
    config_io(move || state.store.learned_frequencies())
        .await
        .map(Json)
}

async fn update(
    State(state): State<Arc<Server>>,
    Json(update): Json<Update>,
) -> Result<Json<LearnedFrequencies>, ApiError> {
    config_io(move || {
        state
            .store
            .update_learned_frequencies(update.frequencies, update.expected)
    })
    .await
    .map(Json)
}

async fn preview_import(source: String) -> Result<Json<LearnedFrequencies>, ApiError> {
    config_io(move || LearnedFrequencies::parse(&source).map_err(ConfigError::from))
        .await
        .map(Json)
}

async fn preview_rime_import(
    Json(import): Json<RimeImport>,
) -> Result<Json<RimeLearningImport>, ApiError> {
    config_io(move || {
        import
            .frequencies
            .preview_rime_export(&import.source)
            .map_err(ConfigError::from)
    })
    .await
    .map(Json)
}

async fn export(State(state): State<Arc<Server>>) -> Result<impl IntoResponse, ApiError> {
    let yaml = config_io(move || Ok(state.store.learned_frequencies()?.to_yaml()?)).await?;
    Ok(yaml_attachment(
        yaml,
        "attachment; filename=AxRime-learning.yaml",
    ))
}

async fn export_sync(State(state): State<Arc<Server>>) -> Result<impl IntoResponse, ApiError> {
    let yaml = config_io(move || state.store.export_learning_sync()).await?;
    Ok(yaml_attachment(
        yaml,
        "attachment; filename=AxRime-learning-sync.yaml",
    ))
}

async fn preview_sync(
    State(state): State<Arc<Server>>,
    source: String,
) -> Result<Json<LearningSyncPreview>, ApiError> {
    config_io(move || state.store.preview_learning_sync(&source))
        .await
        .map(Json)
}

async fn apply_sync(
    State(state): State<Arc<Server>>,
    Json(update): Json<SyncUpdate>,
) -> Result<Json<LearnedFrequencies>, ApiError> {
    config_io(move || {
        state
            .store
            .apply_learning_sync(&update.source, &update.revision)
    })
    .await
    .map(Json)
}

fn yaml_attachment(yaml: String, disposition: &'static str) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "application/yaml; charset=utf-8"),
            (header::CONTENT_DISPOSITION, disposition),
        ],
        yaml,
    )
}
