use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::sync::Arc;

use axrime_core::PinyinDictionary;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Serialize;

use super::{ApiError, Server, blocking};

const PINYIN_DICTIONARY_LIMIT: usize = 32 * 1024 * 1024;

pub(super) fn routes() -> Router<Arc<Server>> {
    Router::new()
        .route("/dictionary/pinyin", get(status))
        .route("/dictionary/pinyin/export", get(export))
        .route(
            "/dictionary/pinyin/import",
            post(import).layer(DefaultBodyLimit::max(PINYIN_DICTIONARY_LIMIT)),
        )
        .route("/dictionary/pinyin/reset", post(reset))
}

#[derive(Serialize)]
struct DictionaryStatus {
    custom: bool,
}

async fn status(State(state): State<Arc<Server>>) -> Result<Json<DictionaryStatus>, ApiError> {
    let path = state.store.pinyin_dictionary_path();
    blocking(move || {
        let custom = path.try_exists().map_err(|error| io_error(&path, error))?;
        Ok(Json(DictionaryStatus { custom }))
    })
    .await
}

async fn import(
    State(state): State<Arc<Server>>,
    source: String,
) -> Result<Json<DictionaryStatus>, ApiError> {
    let path = state.store.pinyin_dictionary_path();
    blocking(move || {
        let dictionary = PinyinDictionary::parse(&source)
            .map_err(|error| invalid_dictionary(error.to_string()))?;
        if dictionary.is_empty() {
            return Err(invalid_dictionary("dictionary has no entries".into()));
        }

        let parent = path.parent().filter(|path| !path.as_os_str().is_empty());
        let parent = parent.unwrap_or(Path::new("."));
        fs::create_dir_all(parent).map_err(|error| io_error(&path, error))?;
        let mut file =
            tempfile::NamedTempFile::new_in(parent).map_err(|error| io_error(&path, error))?;
        file.write_all(source.as_bytes())
            .and_then(|()| file.as_file().sync_all())
            .map_err(|error| io_error(&path, error))?;
        // Publish the derived index first so the dictionary watcher can reuse it
        // as soon as it sees the new YAML. Readers verify the source digest.
        if let Err(error) = dictionary.cache_parsed_yaml(&path, &source) {
            eprintln!(
                "AxRime: {}: could not cache pinyin dictionary: {error}",
                path.display()
            );
        }
        file.persist(&path)
            .map_err(|error| io_error(&path, error.error))?;
        Ok(Json(DictionaryStatus { custom: true }))
    })
    .await
}

async fn export(State(state): State<Arc<Server>>) -> Result<impl IntoResponse, ApiError> {
    let path = state.store.pinyin_dictionary_path();
    let data = blocking(move || fs::read(&path).map_err(|error| io_error(&path, error))).await?;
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
    let path = state.store.pinyin_dictionary_path();
    blocking(move || {
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(io_error(&path, error)),
        }
        if let Err(error) = PinyinDictionary::discard_cached_index(&path) {
            eprintln!(
                "AxRime: {}: could not remove pinyin index: {error}",
                path.display()
            );
        }
        Ok(Json(DictionaryStatus { custom: false }))
    })
    .await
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
