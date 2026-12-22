use std::sync::Arc;

use axrime_config::Error as ConfigError;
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
    Ok((
        [
            (header::CONTENT_TYPE, "application/yaml; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=AxRime-learning.yaml",
            ),
        ],
        yaml,
    ))
}
