use std::sync::Arc;

use axrime_config::Error as ConfigError;
use axrime_core::{PersonalDictionary, RimePersonalImport};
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
            "/dictionary/personal",
            get(read).put(update).layer(DefaultBodyLimit::disable()),
        )
        .route("/dictionary/personal/export", get(export))
        .route(
            "/dictionary/personal/import",
            post(preview_import).layer(DefaultBodyLimit::disable()),
        )
        .route(
            "/dictionary/personal/import-rime",
            post(preview_rime_import).layer(DefaultBodyLimit::disable()),
        )
}

#[derive(Deserialize)]
struct Update {
    dictionary: PersonalDictionary,
    expected: PersonalDictionary,
}

async fn read(State(state): State<Arc<Server>>) -> Result<Json<PersonalDictionary>, ApiError> {
    config_io(move || state.store.personal_dictionary())
        .await
        .map(Json)
}

async fn update(
    State(state): State<Arc<Server>>,
    Json(update): Json<Update>,
) -> Result<Json<PersonalDictionary>, ApiError> {
    config_io(move || {
        state
            .store
            .update_personal_dictionary(update.dictionary, &update.expected)
    })
    .await
    .map(Json)
}

async fn preview_import(source: String) -> Result<Json<PersonalDictionary>, ApiError> {
    config_io(move || PersonalDictionary::parse(&source).map_err(ConfigError::from))
        .await
        .map(Json)
}

async fn preview_rime_import(source: String) -> Result<Json<RimePersonalImport>, ApiError> {
    config_io(move || PersonalDictionary::preview_rime_export(&source).map_err(ConfigError::from))
        .await
        .map(Json)
}

async fn export(State(state): State<Arc<Server>>) -> Result<impl IntoResponse, ApiError> {
    let yaml = config_io(move || Ok(state.store.personal_dictionary()?.to_yaml()?)).await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/yaml; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=AxRime-personal.yaml",
            ),
        ],
        yaml,
    ))
}
