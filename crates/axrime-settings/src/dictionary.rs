use std::fs;
use std::io;
use std::path::Path;
use std::sync::Arc;

use axrime_config::Error as ConfigError;
use axrime_core::PinyinDictionary;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use super::{ApiError, Server, blocking};

const PINYIN_DICTIONARY_LIMIT: usize = 32 * 1024 * 1024;
const PINYIN_TABLES_LIMIT: usize = 64 * 1024 * 1024;

pub(super) fn routes() -> Router<Arc<Server>> {
    Router::new()
        .route("/dictionary/pinyin", get(status))
        .route("/dictionary/pinyin/export", get(export))
        .route(
            "/dictionary/pinyin/import",
            post(import).layer(DefaultBodyLimit::max(PINYIN_DICTIONARY_LIMIT)),
        )
        .route(
            "/dictionary/pinyin/import-tables",
            post(import_tables).layer(DefaultBodyLimit::max(PINYIN_TABLES_LIMIT * 2)),
        )
        .route("/dictionary/pinyin/reset", post(reset))
}

#[derive(Serialize)]
struct DictionaryStatus {
    custom: bool,
}

async fn status(State(state): State<Arc<Server>>) -> Result<Json<DictionaryStatus>, ApiError> {
    blocking(move || {
        let compiled = state.store.compiled_pinyin_dictionary_path();
        let legacy = state.store.pinyin_dictionary_path();
        let custom = compiled
            .try_exists()
            .map_err(|error| io_error(&compiled, error))?
            || legacy
                .try_exists()
                .map_err(|error| io_error(&legacy, error))?;
        Ok(Json(DictionaryStatus { custom }))
    })
    .await
}

async fn import(
    State(state): State<Arc<Server>>,
    source: String,
) -> Result<Json<DictionaryStatus>, ApiError> {
    blocking(move || {
        state
            .store
            .import_pinyin_dictionary(&source)
            .map_err(import_error)?;
        Ok(Json(DictionaryStatus { custom: true }))
    })
    .await
}

#[derive(Deserialize)]
struct TableUpload {
    file: String,
    source: String,
}

#[derive(Serialize)]
struct BatchStatus {
    skipped_rows: usize,
    generation_tables: usize,
}

async fn import_tables(
    State(state): State<Arc<Server>>,
    Json(tables): Json<Vec<TableUpload>>,
) -> Result<Json<BatchStatus>, ApiError> {
    if tables.iter().map(|table| table.source.len()).sum::<usize>() > PINYIN_TABLES_LIMIT {
        return Err(ApiError {
            status: StatusCode::PAYLOAD_TOO_LARGE,
            kind: "dictionary",
            detail: "Dictionary files exceed 64 MiB in total".into(),
        });
    }
    blocking(move || {
        let files: Vec<_> = tables
            .iter()
            .map(|table| (table.file.as_str(), table.source.as_str()))
            .collect();
        let report = state
            .store
            .import_pinyin_tables(&files)
            .map_err(import_error)?;
        Ok(Json(BatchStatus {
            skipped_rows: report.skipped_rows,
            generation_tables: report.generation_tables,
        }))
    })
    .await
}

async fn export(State(state): State<Arc<Server>>) -> Result<impl IntoResponse, ApiError> {
    let data = blocking(move || {
        let compiled = state.store.compiled_pinyin_dictionary_path();
        match PinyinDictionary::compiled_yaml(&compiled) {
            Ok(yaml) => Ok(yaml.into_bytes()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let legacy = state.store.pinyin_dictionary_path();
                fs::read(&legacy).map_err(|error| io_error(&legacy, error))
            }
            Err(error) => Err(io_error(&compiled, error)),
        }
    })
    .await?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/yaml; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=AxRime-pinyin.dict.yaml",
            ),
        ],
        data,
    ))
}

async fn reset(State(state): State<Arc<Server>>) -> Result<Json<DictionaryStatus>, ApiError> {
    blocking(move || {
        state
            .store
            .reset_pinyin_dictionary()
            .map_err(dictionary_error)?;
        Ok(Json(DictionaryStatus { custom: false }))
    })
    .await
}

fn dictionary_error(error: ConfigError) -> ApiError {
    match error {
        ConfigError::Io { path, source } => io_error(&path, source),
        error => error.into(),
    }
}

fn import_error(error: ConfigError) -> ApiError {
    match error {
        ConfigError::Io { source, .. } if source.kind() == io::ErrorKind::InvalidData => {
            invalid_dictionary(source.to_string())
        }
        error => dictionary_error(error),
    }
}

fn invalid_dictionary(detail: String) -> ApiError {
    ApiError {
        status: StatusCode::UNPROCESSABLE_ENTITY,
        kind: "invalid_dictionary",
        detail,
    }
}

fn io_error(path: &Path, error: io::Error) -> ApiError {
    let status = if error.kind() == io::ErrorKind::NotFound {
        StatusCode::NOT_FOUND
    } else {
        StatusCode::INTERNAL_SERVER_ERROR
    };
    ApiError {
        status,
        kind: "dictionary",
        detail: format!("{}: {error}", path.display()),
    }
}
