use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, StatusCode, Uri},
    response::{Html, IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::path_guard::PathGuard;
use super::security::inject_meta_token;

#[derive(Clone)]
pub struct AssetState {
    pub path_guard: Arc<PathGuard>,
    pub static_dir: PathBuf,
    pub session_token: String,
}

#[derive(Deserialize)]
pub struct AssetQuery {
    pub path: String,
}

fn content_type_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("html") => "text/html; charset=utf-8",
        Some("js") | Some("mjs") => "application/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("ico") => "image/x-icon",
        Some("woff") => "font/woff",
        Some("woff2") => "font/woff2",
        Some("ttf") => "font/ttf",
        Some("mp3") => "audio/mpeg",
        Some("ogg") => "audio/ogg",
        Some("wav") => "audio/wav",
        Some("flac") => "audio/flac",
        Some("wasm") => "application/wasm",
        Some("txt") | Some("pgn") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn parse_range(range_header: &str, total_len: usize) -> Option<(usize, usize)> {
    if total_len == 0 {
        return None;
    }
    let range_str = range_header.strip_prefix("bytes=")?;
    let (start_str, end_str) = range_str.split_once('-')?;
    let start_str = start_str.trim();
    let end_str = end_str.trim();

    let start = if start_str.is_empty() {
        let suffix: usize = end_str.parse().ok()?;
        total_len.saturating_sub(suffix)
    } else {
        start_str.parse().ok()?
    };

    let end = if end_str.is_empty() {
        total_len - 1
    } else {
        end_str.parse::<usize>().ok()?.min(total_len - 1)
    };

    if start <= end && start < total_len {
        Some((start, end))
    } else {
        None
    }
}

/// Serve sandboxed local assets (sounds, engine icons, local images) with HTTP Range support.
pub async fn serve_asset(
    State(state): State<Arc<AssetState>>,
    Query(q): Query<AssetQuery>,
    headers: HeaderMap,
) -> Response {
    let raw = PathBuf::from(&q.path);
    let path = match state.path_guard.validate_read(&raw) {
        Ok(p) => p,
        Err(e) => {
            return (StatusCode::FORBIDDEN, Json(json!({ "error": e.to_string() })))
                .into_response()
        }
    };

    let data = match tokio::fs::read(&path).await {
        Ok(d) => d,
        Err(_) => return StatusCode::NOT_FOUND.into_response(),
    };
    let total_len = data.len();
    let content_type = content_type_for(&path);

    if let Some(range_val) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        if let Some((start, end)) = parse_range(range_val, total_len) {
            let chunk = data[start..=end].to_vec();
            return (
                StatusCode::PARTIAL_CONTENT,
                [
                    (header::CONTENT_TYPE, content_type.to_string()),
                    (header::ACCEPT_RANGES, "bytes".to_string()),
                    (header::CONTENT_LENGTH, chunk.len().to_string()),
                    (
                        header::CONTENT_RANGE,
                        format!("bytes {start}-{end}/{total_len}"),
                    ),
                    (header::CACHE_CONTROL, "private, max-age=3600".to_string()),
                ],
                chunk,
            )
                .into_response();
        }
    }

    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, content_type.to_string()),
            (header::ACCEPT_RANGES, "bytes".to_string()),
            (header::CONTENT_LENGTH, total_len.to_string()),
            (header::CACHE_CONTROL, "private, max-age=3600".to_string()),
        ],
        data,
    )
        .into_response()
}

/// Static SPA handler serving Vite's built `--static-dir` and injecting the per-session
/// `<meta name="en-croissant-web-token">` tag into `index.html`.
pub async fn serve_static(State(state): State<Arc<AssetState>>, uri: Uri) -> Response {
    let req_path = uri.path().trim_start_matches('/');
    let static_canon = match state.static_dir.canonicalize() {
        Ok(p) => p,
        Err(_) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Static frontend directory not found",
            )
                .into_response()
        }
    };

    let serve_index = || async {
        let index_path = static_canon.join("index.html");
        match tokio::fs::read_to_string(&index_path).await {
            Ok(html) => {
                let injected = inject_meta_token(&html, &state.session_token);
                (
                    StatusCode::OK,
                    [(header::CACHE_CONTROL, "no-store")],
                    Html(injected),
                )
                    .into_response()
            }
            Err(_) => (StatusCode::NOT_FOUND, "index.html not found").into_response(),
        }
    };

    if req_path.is_empty() || req_path == "index.html" {
        return serve_index().await;
    }

    let candidate = static_canon.join(req_path);
    if let Ok(canon) = candidate.canonicalize() {
        if canon.starts_with(&static_canon) && canon.is_file() {
            let content_type = content_type_for(&canon);
            return match tokio::fs::read(&canon).await {
                Ok(bytes) => {
                    let cache = if req_path.starts_with("assets/") {
                        "public, max-age=31536000, immutable"
                    } else {
                        "no-cache"
                    };
                    (
                        StatusCode::OK,
                        [
                            (header::CONTENT_TYPE, content_type),
                            (header::CACHE_CONTROL, cache),
                        ],
                        bytes,
                    )
                        .into_response()
                }
                Err(_) => StatusCode::NOT_FOUND.into_response(),
            };
        }
    }

    // SPA fallback for client-side TanStack Router routes (e.g. /databases, /settings, /engines)
    if !req_path.contains('.') {
        return serve_index().await;
    }

    StatusCode::NOT_FOUND.into_response()
}
