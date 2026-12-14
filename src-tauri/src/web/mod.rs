pub mod assets;
pub mod dispatch;
pub mod fs_api;
pub mod http_proxy;
pub mod path_guard;
pub mod security;

use axum::{
    extract::{DefaultBodyLimit, State},
    middleware,
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse,
    },
    routing::{get, post},
    Json, Router,
};
use futures_util::stream::{self, Stream};
use serde_json::json;
use std::{convert::Infallible, path::PathBuf, sync::Arc, time::Duration};
use tokio::sync::{broadcast, watch};

use crate::{
    runtime::{SseEvent, WebRuntime},
    AppState,
};

use self::{
    assets::{serve_asset, serve_static, AssetState},
    dispatch::{invoke_command, DispatchState},
    fs_api::{fs_copy, fs_exists, fs_mkdir, fs_read, fs_readdir, fs_remove, fs_rename, fs_stat, fs_write},
    http_proxy::http_proxy,
    path_guard::PathGuard,
    security::{security_middleware, SecurityConfig, SecurityGuard},
};

#[derive(Clone, Debug)]
pub struct WebServerConfig {
    pub host: String,
    pub port: u16,
    pub data_dir: PathBuf,
    pub docs_dir: Option<PathBuf>,
    pub resource_dir: PathBuf,
    pub static_dir: PathBuf,
    pub engine_dirs: Vec<PathBuf>,
    pub allowed_hosts: Vec<String>,
    pub allowed_origins: Vec<String>,
    pub auth_token: String,
    pub read_only: bool,
}

#[derive(Clone)]
struct MetaState {
    data_dir: PathBuf,
    docs_dir: PathBuf,
    resource_dir: PathBuf,
    read_only: bool,
}

async fn health_handler() -> impl IntoResponse {
    Json(json!({
        "status": "ok",
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

async fn meta_handler(State(meta): State<Arc<MetaState>>) -> impl IntoResponse {
    let data = meta.data_dir.to_string_lossy().into_owned();
    let resource = meta.resource_dir.to_string_lossy().into_owned();
    let docs_root = meta.docs_dir.to_string_lossy().into_owned();
    // En Croissant's frontend resolves `join(documentDir(), "EnCroissant")`.
    // When `--docs-dir` already points at an `EnCroissant` directory, report its
    // parent as `documentDir` while keeping PathGuard strictly locked to `docs_dir`.
    let document_dir = if meta.docs_dir.file_name().and_then(|n| n.to_str()) == Some("EnCroissant")
    {
        meta.docs_dir
            .parent()
            .unwrap_or(&meta.docs_dir)
            .to_string_lossy()
            .into_owned()
    } else {
        docs_root.clone()
    };
    let temp = meta.data_dir.join("tmp").to_string_lossy().into_owned();
    let logs = meta.data_dir.join("logs").to_string_lossy().into_owned();

    let os_type = match std::env::consts::OS {
        "macos" => "macos",
        "windows" => "windows",
        _ => "linux",
    };

    Json(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "platform": os_type,
        "osType": os_type,
        "arch": std::env::consts::ARCH,
        "osVersion": "web-bridge",
        "readOnly": meta.read_only,
        "dirs": {
            "appDataDir": data,
            "appLocalDataDir": data,
            "documentDir": document_dir,
            "docsRoot": docs_root,
            "homeDir": data,
            "tempDir": temp,
            "appLogDir": logs,
            "resourceDir": resource,
        }
    }))
}

#[derive(Clone)]
struct SseState {
    tx: broadcast::Sender<SseEvent>,
    shutdown_rx: watch::Receiver<bool>,
}

async fn sse_events_handler(
    State(sse): State<SseState>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = sse.tx.subscribe();
    let shutdown_rx = sse.shutdown_rx.clone();
    let stream = stream::unfold((rx, shutdown_rx), |(mut rx, mut shutdown_rx)| async move {
        if *shutdown_rx.borrow() {
            return None;
        }
        loop {
            tokio::select! {
                biased;
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        return None;
                    }
                }
                res = rx.recv() => {
                    match res {
                        Ok(ev) => {
                            let data = serde_json::to_string(&ev.payload).unwrap_or_else(|_| "null".into());
                            let sse = Event::default().event(ev.event).data(data);
                            return Some((Ok(sse), (rx, shutdown_rx)));
                        }
                        Err(broadcast::error::RecvError::Lagged(skipped)) => {
                            log::warn!("SSE client lagged by {skipped} events");
                            continue;
                        }
                        Err(broadcast::error::RecvError::Closed) => return None,
                    }
                }
            }
        }
    });

    Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("ping"),
    )
}

pub fn build_router(
    cfg: &WebServerConfig,
    app_state: Arc<AppState>,
    shutdown_rx: watch::Receiver<bool>,
) -> std::io::Result<(Router, Arc<SecurityGuard>)> {
    let path_guard = Arc::new(PathGuard::new(
        cfg.data_dir.clone(),
        cfg.docs_dir.clone(),
        Some(cfg.resource_dir.clone()),
        cfg.engine_dirs.clone(),
        cfg.read_only,
    )?);

    // Ensure standard subdirectories exist when writable.
    if !cfg.read_only {
        for sub in ["db", "engines", "puzzles", "documents", "tmp", "logs"] {
            let _ = std::fs::create_dir_all(path_guard.data_dir().join(sub));
        }
    }

    let (tx, _rx) = broadcast::channel::<SseEvent>(1024);
    let runtime = WebRuntime::shared(tx.clone(), cfg.resource_dir.clone());

    let guard = Arc::new(SecurityGuard::new(SecurityConfig {
        host: cfg.host.clone(),
        allowed_hosts: cfg.allowed_hosts.clone(),
        allowed_origins: cfg.allowed_origins.clone(),
        auth_token: cfg.auth_token.clone(),
    }));

    let dispatch_state = Arc::new(DispatchState {
        app_state,
        runtime,
        path_guard: path_guard.clone(),
    });

    let asset_state = Arc::new(AssetState {
        path_guard: path_guard.clone(),
        static_dir: cfg.static_dir.clone(),
        session_token: cfg.auth_token.clone(),
    });

    let meta_state = Arc::new(MetaState {
        data_dir: path_guard.data_dir().to_path_buf(),
        docs_dir: path_guard
            .docs_dir()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| path_guard.data_dir().join("documents")),
        resource_dir: path_guard
            .resource_dir()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| cfg.resource_dir.clone()),
        read_only: cfg.read_only,
    });

    let invoke_router = Router::new()
        .route("/api/invoke/:cmd", post(invoke_command))
        .with_state(dispatch_state);

    let fs_router = Router::new()
        .route("/api/fs/read", get(fs_read))
        .route(
            "/api/fs/write",
            post(fs_write).layer(DefaultBodyLimit::max(64 * 1024 * 1024)),
        )
        .route("/api/fs/readdir", get(fs_readdir))
        .route("/api/fs/exists", get(fs_exists))
        .route("/api/fs/stat", get(fs_stat))
        .route("/api/fs/mkdir", post(fs_mkdir))
        .route("/api/fs/remove", post(fs_remove))
        .route("/api/fs/rename", post(fs_rename))
        .route("/api/fs/copy", post(fs_copy))
        .with_state(path_guard);

    let events_router = Router::new()
        .route("/api/events", get(sse_events_handler))
        .with_state(SseState { tx, shutdown_rx });

    let meta_router = Router::new()
        .route("/api/health", get(health_handler))
        .route("/api/meta", get(meta_handler))
        .with_state(meta_state);

    let http_router = Router::new().route("/api/http", post(http_proxy));

    let asset_router = Router::new()
        .route("/api/asset", get(serve_asset))
        .fallback(get(serve_static))
        .with_state(asset_state);

    let app = Router::new()
        .merge(invoke_router)
        .merge(fs_router)
        .merge(events_router)
        .merge(meta_router)
        .merge(http_router)
        .merge(asset_router)
        .layer(middleware::from_fn_with_state(
            guard.clone(),
            security_middleware,
        ));

    Ok((app, guard))
}
