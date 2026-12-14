use axum::{
    body::Bytes,
    extract::{Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::Arc;

use super::path_guard::{PathError, PathGuard};

fn path_err_response(err: PathError) -> Response {
    let status = match &err {
        PathError::ReadOnly | PathError::OutsideSandbox(_) => StatusCode::FORBIDDEN,
        PathError::Invalid(_) => StatusCode::BAD_REQUEST,
        PathError::Io(io) if io.kind() == std::io::ErrorKind::NotFound => StatusCode::NOT_FOUND,
        PathError::Io(_) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    (status, Json(json!({ "error": err.to_string() }))).into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathQuery {
    pub path: String,
    #[serde(default)]
    pub base_dir: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MkdirRequest {
    pub path: String,
    #[serde(default)]
    pub base_dir: Option<String>,
    #[serde(default)]
    pub recursive: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveRequest {
    pub path: String,
    #[serde(default)]
    pub base_dir: Option<String>,
    #[serde(default)]
    pub recursive: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairPathRequest {
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub from_base_dir: Option<String>,
    #[serde(default)]
    pub to_base_dir: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirEntryDto {
    pub name: String,
    pub is_directory: bool,
    pub is_file: bool,
    pub is_symlink: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatDto {
    pub is_file: bool,
    pub is_directory: bool,
    pub is_symlink: bool,
    pub size: u64,
    pub mtime: Option<u64>,
}

pub async fn fs_read(
    State(guard): State<Arc<PathGuard>>,
    Query(q): Query<PathQuery>,
) -> Response {
    let raw = guard.resolve_with_base(&q.path, q.base_dir.as_deref());
    let path = match guard.validate_read(&raw) {
        Ok(p) => p,
        Err(e) => return path_err_response(e),
    };
    match tokio::fs::read(&path).await {
        Ok(bytes) => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/octet-stream")],
            bytes,
        )
            .into_response(),
        Err(e) => path_err_response(PathError::Io(e)),
    }
}

pub async fn fs_write(
    State(guard): State<Arc<PathGuard>>,
    Query(q): Query<PathQuery>,
    body: Bytes,
) -> Response {
    let raw = guard.resolve_with_base(&q.path, q.base_dir.as_deref());
    let path = match guard.validate_write(&raw) {
        Ok(p) => p,
        Err(e) => return path_err_response(e),
    };
    if let Some(parent) = path.parent() {
        if !parent.exists() {
            if let Err(e) = tokio::fs::create_dir_all(parent).await {
                return path_err_response(PathError::Io(e));
            }
        }
    }
    match tokio::fs::write(&path, &body).await {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
        Err(e) => path_err_response(PathError::Io(e)),
    }
}

pub async fn fs_readdir(
    State(guard): State<Arc<PathGuard>>,
    Query(q): Query<PathQuery>,
) -> Response {
    let raw = guard.resolve_with_base(&q.path, q.base_dir.as_deref());
    let path = match guard.validate_read(&raw) {
        Ok(p) => p,
        Err(e) => return path_err_response(e),
    };
    let mut rd = match tokio::fs::read_dir(&path).await {
        Ok(rd) => rd,
        Err(e) => return path_err_response(PathError::Io(e)),
    };
    let mut entries = Vec::new();
    while let Ok(Some(entry)) = rd.next_entry().await {
        let name = entry.file_name().to_string_lossy().into_owned();
        let ft = match entry.file_type().await {
            Ok(ft) => ft,
            Err(_) => continue,
        };
        entries.push(DirEntryDto {
            name,
            is_directory: ft.is_dir(),
            is_file: ft.is_file(),
            is_symlink: ft.is_symlink(),
        });
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    (StatusCode::OK, Json(entries)).into_response()
}

pub async fn fs_exists(
    State(guard): State<Arc<PathGuard>>,
    Query(q): Query<PathQuery>,
) -> Response {
    let raw = guard.resolve_with_base(&q.path, q.base_dir.as_deref());
    let path = match guard.validate_read(&raw) {
        Ok(p) => p,
        Err(e) => return path_err_response(e),
    };
    let exists = tokio::fs::try_exists(&path).await.unwrap_or(false);
    (StatusCode::OK, Json(json!({ "exists": exists }))).into_response()
}

pub async fn fs_stat(
    State(guard): State<Arc<PathGuard>>,
    Query(q): Query<PathQuery>,
) -> Response {
    let raw = guard.resolve_with_base(&q.path, q.base_dir.as_deref());
    let path = match guard.validate_read(&raw) {
        Ok(p) => p,
        Err(e) => return path_err_response(e),
    };
    match tokio::fs::metadata(&path).await {
        Ok(meta) => {
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64);
            (
                StatusCode::OK,
                Json(StatDto {
                    is_file: meta.is_file(),
                    is_directory: meta.is_dir(),
                    is_symlink: meta.file_type().is_symlink(),
                    size: meta.len(),
                    mtime,
                }),
            )
                .into_response()
        }
        Err(e) => path_err_response(PathError::Io(e)),
    }
}

pub async fn fs_mkdir(
    State(guard): State<Arc<PathGuard>>,
    Json(req): Json<MkdirRequest>,
) -> Response {
    let raw = guard.resolve_with_base(&req.path, req.base_dir.as_deref());
    let path = match guard.validate_write(&raw) {
        Ok(p) => p,
        Err(e) => return path_err_response(e),
    };
    let res = if req.recursive {
        tokio::fs::create_dir_all(&path).await
    } else {
        tokio::fs::create_dir(&path).await
    };
    match res {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
        Err(e) => path_err_response(PathError::Io(e)),
    }
}

pub async fn fs_remove(
    State(guard): State<Arc<PathGuard>>,
    Json(req): Json<RemoveRequest>,
) -> Response {
    let raw = guard.resolve_with_base(&req.path, req.base_dir.as_deref());
    let path = match guard.validate_write(&raw) {
        Ok(p) => p,
        Err(e) => return path_err_response(e),
    };
    if path == guard.data_dir() {
        return path_err_response(PathError::OutsideSandbox(
            "Cannot remove root data directory".into(),
        ));
    }
    let meta = match tokio::fs::metadata(&path).await {
        Ok(m) => m,
        Err(e) => return path_err_response(PathError::Io(e)),
    };
    let res = if meta.is_dir() {
        if req.recursive {
            tokio::fs::remove_dir_all(&path).await
        } else {
            tokio::fs::remove_dir(&path).await
        }
    } else {
        tokio::fs::remove_file(&path).await
    };
    match res {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
        Err(e) => path_err_response(PathError::Io(e)),
    }
}

pub async fn fs_rename(
    State(guard): State<Arc<PathGuard>>,
    Json(req): Json<PairPathRequest>,
) -> Response {
    let raw_from = guard.resolve_with_base(&req.from, req.from_base_dir.as_deref());
    let raw_to = guard.resolve_with_base(&req.to, req.to_base_dir.as_deref());
    let from = match guard.validate_write(&raw_from) {
        Ok(p) => p,
        Err(e) => return path_err_response(e),
    };
    let to = match guard.validate_write(&raw_to) {
        Ok(p) => p,
        Err(e) => return path_err_response(e),
    };
    match tokio::fs::rename(&from, &to).await {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
        Err(e) => path_err_response(PathError::Io(e)),
    }
}

pub async fn fs_copy(
    State(guard): State<Arc<PathGuard>>,
    Json(req): Json<PairPathRequest>,
) -> Response {
    let raw_from = guard.resolve_with_base(&req.from, req.from_base_dir.as_deref());
    let raw_to = guard.resolve_with_base(&req.to, req.to_base_dir.as_deref());
    let from = match guard.validate_read(&raw_from) {
        Ok(p) => p,
        Err(e) => return path_err_response(e),
    };
    let to = match guard.validate_write(&raw_to) {
        Ok(p) => p,
        Err(e) => return path_err_response(e),
    };
    match tokio::fs::copy(&from, &to).await {
        Ok(_) => (StatusCode::OK, Json(json!({ "ok": true }))).into_response(),
        Err(e) => path_err_response(PathError::Io(e)),
    }
}
