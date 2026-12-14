use std::path::PathBuf;
use std::sync::Arc;

use serde::Serialize;
use serde_json::Value;
#[cfg(feature = "desktop")]
use tauri::{Emitter, Manager};
#[cfg(feature = "desktop")]
use tauri_plugin_opener::OpenerExt;
use tokio::sync::broadcast;

use crate::error::Error;

/// Broadcast event emitted by backend commands and forwarded over SSE in web mode.
#[derive(Clone, Debug, Serialize)]
pub struct SseEvent {
    pub event: String,
    pub payload: Value,
}

/// Minimal host runtime abstraction separating En Croissant's core logic from
/// Tauri's `AppHandle`. Desktop implements this over `tauri::AppHandle`;
/// `en-croissant-web` implements it over a `tokio::sync::broadcast` SSE channel
/// and CLI-configured resource directory.
pub trait RuntimeCtx: Send + Sync + 'static {
    fn emit_json(&self, event: &str, payload: Value) -> Result<(), Error>;
    fn resource_dir(&self) -> Result<PathBuf, Error>;
    fn open_url(&self, url: &str) -> Result<(), Error>;
}

pub type SharedRuntime = Arc<dyn RuntimeCtx>;

pub fn emit_event<T: Serialize>(
    rt: &dyn RuntimeCtx,
    event: &str,
    payload: &T,
) -> Result<(), Error> {
    let value = serde_json::to_value(payload)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
    rt.emit_json(event, value)
}

/// Desktop implementation backed by `tauri::AppHandle`.
#[cfg(feature = "desktop")]
pub struct TauriRuntime {
    app: tauri::AppHandle,
}

#[cfg(feature = "desktop")]
impl TauriRuntime {
    pub fn shared(app: tauri::AppHandle) -> SharedRuntime {
        Arc::new(Self { app })
    }
}

#[cfg(feature = "desktop")]
impl RuntimeCtx for TauriRuntime {
    fn emit_json(&self, event: &str, payload: Value) -> Result<(), Error> {
        self.app.emit(event, payload)?;
        Ok(())
    }

    fn resource_dir(&self) -> Result<PathBuf, Error> {
        Ok(self.app.path().resource_dir()?)
    }

    fn open_url(&self, url: &str) -> Result<(), Error> {
        self.app.opener().open_url(url, None::<&str>)?;
        Ok(())
    }
}

/// Web implementation backed by an SSE broadcast channel and a configured resource directory.
pub struct WebRuntime {
    tx: broadcast::Sender<SseEvent>,
    resource_dir: PathBuf,
}

impl WebRuntime {
    pub fn new(tx: broadcast::Sender<SseEvent>, resource_dir: PathBuf) -> Self {
        Self { tx, resource_dir }
    }

    pub fn shared(tx: broadcast::Sender<SseEvent>, resource_dir: PathBuf) -> SharedRuntime {
        Arc::new(Self::new(tx, resource_dir))
    }
}

impl RuntimeCtx for WebRuntime {
    fn emit_json(&self, event: &str, payload: Value) -> Result<(), Error> {
        // Ignore SendError when no SSE client is currently connected.
        let _ = self.tx.send(SseEvent {
            event: event.to_string(),
            payload,
        });
        Ok(())
    }

    fn resource_dir(&self) -> Result<PathBuf, Error> {
        Ok(self.resource_dir.clone())
    }

    fn open_url(&self, url: &str) -> Result<(), Error> {
        let _ = self.tx.send(SseEvent {
            event: "web-open-url".to_string(),
            payload: Value::String(url.to_string()),
        });
        Ok(())
    }
}
