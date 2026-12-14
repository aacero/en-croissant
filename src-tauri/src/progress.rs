use dashmap::DashMap;
use serde::Serialize;
use specta::Type;
#[cfg(feature = "desktop")]
use tauri_specta::Event;

use crate::error::Error;
use crate::runtime::{emit_event, RuntimeCtx};

#[derive(Clone, Debug, Serialize, Type)]
pub struct ProgressItem {
    pub id: String,
    pub progress: f32,
    pub finished: bool,
}

#[derive(Clone, Debug, Serialize, Type)]
#[cfg_attr(feature = "desktop", derive(Event))]
pub struct ProgressEvent {
    pub id: String,
    pub progress: f32,
    pub finished: bool,
}

pub type ProgressStore = DashMap<String, ProgressItem>;

pub fn update_progress(
    store: &ProgressStore,
    rt: &dyn RuntimeCtx,
    id: String,
    progress: f32,
    finished: bool,
) -> Result<(), Error> {
    let item = ProgressItem {
        id: id.clone(),
        progress,
        finished,
    };

    store.insert(id.clone(), item.clone());

    let event = ProgressEvent {
        id: item.id,
        progress: item.progress,
        finished: item.finished,
    };
    emit_event(rt, "progress-event", &event)?;

    Ok(())
}

pub fn get_progress_impl(id: String, state: &crate::AppState) -> Option<ProgressItem> {
    state.progress_state.get(&id).map(|v| v.clone())
}

pub fn clear_progress_impl(id: String, state: &crate::AppState) {
    state.progress_state.remove(&id);
}

#[cfg(feature = "desktop")]
#[tauri::command]
#[specta::specta]
pub fn get_progress(id: String, state: tauri::State<'_, crate::AppState>) -> Option<ProgressItem> {
    get_progress_impl(id, &state)
}

#[cfg(feature = "desktop")]
#[tauri::command]
#[specta::specta]
pub fn clear_progress(id: String, state: tauri::State<'_, crate::AppState>) {
    clear_progress_impl(id, &state);
}
