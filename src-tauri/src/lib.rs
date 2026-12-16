pub mod chess;
pub mod db;
pub mod engine;
pub mod error;
pub mod fs;
pub mod game;
pub mod lexer;
pub mod oauth;
pub mod opening;
pub mod pgn;
pub mod progress;
pub mod puzzle;
pub mod runtime;
#[cfg(feature = "desktop")]
pub mod sound;
pub mod vision;
pub mod web;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use chess::EngineProcess;
#[cfg(feature = "desktop")]
use chess::{
    analyze_game, cancel_analysis, get_best_moves, get_engine_config, get_engine_logs,
    kill_engine, kill_engines, stop_engine, BestMovesPayload,
};
use dashmap::DashMap;
#[cfg(feature = "desktop")]
use db::{
    compact_database, convert_legacy_database, convert_pgn, delete_database, delete_db_game,
    delete_duplicated_games, delete_empty_games, edit_db_info, export_to_pgn, get_db_info,
    get_games, get_player, get_players, get_players_game_info, get_tournaments, merge_players,
    search_position, write_db_game, DatabaseProgress,
};
use derivative::Derivative;
#[cfg(feature = "desktop")]
use fs::{download_file, file_exists, get_file_metadata, set_file_as_executable};
use game::GameManager;
#[cfg(feature = "desktop")]
use game::{
    abort_game, get_game_engine_logs, get_game_state, make_game_move, resign_game, start_game,
    take_back_game_move, ClockUpdateEvent, GameMoveEvent, GameOverEvent,
};
#[cfg(feature = "desktop")]
use lexer::lex_pgn;
#[cfg(feature = "desktop")]
use log::LevelFilter;
use oauth::AuthState;
#[cfg(feature = "desktop")]
use oauth::authenticate;
#[cfg(feature = "desktop")]
use opening::{
    get_opening_from_fen, get_opening_from_fens, get_opening_from_name, search_opening_name,
};
#[cfg(feature = "desktop")]
use pgn::{count_pgn_games, delete_game, read_games, write_game};
use progress::ProgressStore;
#[cfg(feature = "desktop")]
use progress::{clear_progress, get_progress, ProgressEvent};
#[cfg(feature = "desktop")]
use puzzle::{
    delete_puzzle_database, get_puzzle, get_puzzle_db_info, get_puzzle_themes,
    get_themes_for_puzzle,
};
#[cfg(feature = "desktop")]
use sound::get_sound_server_port;
#[cfg(all(feature = "desktop", debug_assertions))]
use specta_typescript::{BigIntExportBehavior, Typescript};
use sysinfo::SystemExt;
#[cfg(feature = "desktop")]
use tauri::{Emitter, Manager, Window};
#[cfg(feature = "desktop")]
use tauri_plugin_log::{Target, TargetKind};

#[derive(Derivative)]
#[derivative(Default)]
pub struct AppState {
    pub(crate) duckdb_connection_pool:
        DashMap<String, Option<Arc<r2d2::Pool<duckdb::DuckdbConnectionManager>>>>,
    pub(crate) player_catalogs: DashMap<String, Arc<Mutex<Option<duckdb::Connection>>>>,
    pub(crate) aixchess_extension_path: Mutex<Option<PathBuf>>,
    pub(crate) position_caches: DashMap<String, Arc<Mutex<db::PositionCache>>>,
    pub(crate) pgn_offsets: DashMap<String, Vec<u64>>,

    pub(crate) engine_processes: DashMap<(String, String), Arc<tokio::sync::Mutex<EngineProcess>>>,
    pub(crate) analysis_cancel_flags: DashMap<String, Arc<AtomicBool>>,
    pub(crate) auth: AuthState,
    pub(crate) game_manager: GameManager,
    pub(crate) progress_state: ProgressStore,
    pub(crate) read_only: bool,
}

#[derive(serde::Serialize, Debug, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct StopEnginesSummary {
    pub engines_stopped: usize,
    pub analysis_jobs_cancelled: usize,
    pub games_aborted: usize,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ReapEnginesSummary {
    pub timed_out_searches: usize,
    pub idle_evicted: usize,
}

impl AppState {
    pub fn new_with_read_only(read_only: bool) -> Self {
        Self {
            read_only,
            ..Self::default()
        }
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    pub fn set_aixchess_extension_path(&self, path: PathBuf) {
        *self
            .aixchess_extension_path
            .lock()
            .expect("aixchess extension path mutex poisoned") = Some(path);
    }

    pub fn kill_all_engines_sync(&self) {
        for entry in self.engine_processes.iter() {
            if let Ok(mut process) = entry.value().try_lock() {
                process.kill_sync();
            }
        }
    }

    pub async fn stop_all_engines(&self) -> StopEnginesSummary {
        let mut analysis_jobs_cancelled = 0;
        for entry in self.analysis_cancel_flags.iter() {
            if !entry.value().swap(true, std::sync::atomic::Ordering::SeqCst) {
                analysis_jobs_cancelled += 1;
            }
        }

        let keys: Vec<_> = self
            .engine_processes
            .iter()
            .map(|x| x.key().clone())
            .collect();
        let mut engines_stopped = 0;
        for key in keys {
            if let Some((_, proc_arc)) = self.engine_processes.remove(&key) {
                let mut process = proc_arc.lock().await;
                let _ = process.kill().await;
                engines_stopped += 1;
            }
        }

        let games_aborted = self.game_manager.abort_all_games().await;

        StopEnginesSummary {
            engines_stopped,
            analysis_jobs_cancelled,
            games_aborted,
        }
    }

    pub async fn reap_engine_sessions(
        &self,
        idle_timeout: std::time::Duration,
        max_search_duration: std::time::Duration,
        rt: Option<&dyn runtime::RuntimeCtx>,
    ) -> ReapEnginesSummary {
        let keys: Vec<_> = self
            .engine_processes
            .iter()
            .map(|x| x.key().clone())
            .collect();
        let mut summary = ReapEnginesSummary::default();

        for key in keys {
            let Some(proc_arc) = self.engine_processes.get(&key).map(|e| e.value().clone()) else {
                continue;
            };

            let mut evict_idle = false;
            {
                let mut proc = proc_arc.lock().await;
                if proc.is_running() {
                    if !max_search_duration.is_zero()
                        && proc.is_infinite_search()
                        && proc
                            .search_elapsed()
                            .is_some_and(|elapsed| elapsed >= max_search_duration)
                    {
                        let _ = proc.stop().await;
                        summary.timed_out_searches += 1;
                        if let Some(rt) = rt {
                            let payload = chess::EngineTimeoutPayload {
                                tab: key.0.clone(),
                                engine: key.1.clone(),
                                reason: "max_search_duration".to_string(),
                            };
                            let _ = runtime::emit_event(rt, "engine-timeout", &payload);
                        }
                    }
                } else if !idle_timeout.is_zero() && proc.idle_elapsed() >= idle_timeout {
                    evict_idle = true;
                }
            }

            if evict_idle {
                if let Some((_, removed_arc)) = self.engine_processes.remove(&key) {
                    let mut proc = removed_arc.lock().await;
                    // Re-check under lock in case a search started between check and remove.
                    if proc.is_running() {
                        self.engine_processes.insert(key, removed_arc.clone());
                    } else {
                        let _ = proc.kill().await;
                        summary.idle_evicted += 1;
                    }
                }
            }
        }

        summary
    }
}

#[cfg(feature = "desktop")]
#[tauri::command]
#[specta::specta]
async fn close_splashscreen(window: Window) -> Result<(), String> {
    window
        .get_webview_window("main")
        .expect("no window labeled 'main' found")
        .show()
        .unwrap();
    Ok(())
}

pub fn file_from_args(args: &[String], cwd: &str) -> Option<String> {
    let mut args = args.iter().skip(1);
    let first = args.next()?;
    let file = if first == "--" {
        args.next()?
    } else if first.starts_with('-') {
        return None;
    } else {
        first
    };
    if args.next().is_some() || file.to_ascii_lowercase().starts_with("encroissant:") {
        return None;
    }
    Some(
        std::path::Path::new(cwd)
            .join(file)
            .to_string_lossy()
            .into_owned(),
    )
}

pub fn is_bmi2_compatible_impl() -> bool {
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    if is_x86_feature_detected!("bmi2") {
        return true;
    }
    false
}

pub fn memory_size_impl() -> u32 {
    let total_bytes = sysinfo::System::new_all().total_memory();
    (total_bytes / 1024 / 1024) as u32
}

#[cfg(feature = "desktop")]
#[tauri::command]
#[specta::specta]
fn is_bmi2_compatible() -> bool {
    is_bmi2_compatible_impl()
}

#[cfg(feature = "desktop")]
#[tauri::command]
#[specta::specta]
fn memory_size() -> u32 {
    memory_size_impl()
}

#[cfg(feature = "desktop")]
pub fn run_desktop() {
    let specta_builder = tauri_specta::Builder::new()
        .commands(tauri_specta::collect_commands!(
            close_splashscreen,
            vision::recognize_chess_image,
            get_best_moves,
            analyze_game,
            cancel_analysis,
            stop_engine,
            kill_engine,
            kill_engines,
            get_engine_logs,
            memory_size,
            get_puzzle,
            search_opening_name,
            get_opening_from_fen,
            get_opening_from_fens,
            get_opening_from_name,
            get_players_game_info,
            get_engine_config,
            file_exists,
            get_file_metadata,
            merge_players,
            convert_pgn,
            convert_legacy_database,
            get_player,
            count_pgn_games,
            read_games,
            lex_pgn,
            is_bmi2_compatible,
            delete_game,
            delete_duplicated_games,
            delete_empty_games,
            compact_database,
            set_file_as_executable,
            edit_db_info,
            delete_db_game,
            write_db_game,
            delete_database,
            export_to_pgn,
            db::collection::collection_ids,
            db::collection::export_collection,
            db::collection::copy_collection,
            db::collection::delete_collection,
            authenticate,
            write_game,
            download_file,
            get_tournaments,
            get_db_info,
            get_games,
            search_position,
            get_players,
            get_puzzle_db_info,
            get_puzzle_themes,
            get_themes_for_puzzle,
            delete_puzzle_database,
            start_game,
            get_game_state,
            make_game_move,
            take_back_game_move,
            resign_game,
            abort_game,
            get_game_engine_logs,
            get_progress,
            clear_progress,
            get_sound_server_port
        ))
        .events(tauri_specta::collect_events!(
            BestMovesPayload,
            DatabaseProgress,
            ProgressEvent,
            GameMoveEvent,
            ClockUpdateEvent,
            GameOverEvent
        ));

    #[cfg(debug_assertions)]
    specta_builder
        .export(
            Typescript::default().bigint(BigIntExportBehavior::BigInt),
            "../src/bindings/generated.ts",
        )
        .expect("Failed to export types");

    #[cfg(debug_assertions)]
    let log_targets = [TargetKind::Stdout, TargetKind::Webview];

    #[cfg(not(debug_assertions))]
    let log_targets = [
        TargetKind::Stdout,
        TargetKind::LogDir {
            file_name: Some(String::from("en-croissant.log")),
        },
    ];

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            if let Some(file) = file_from_args(&args, &cwd) {
                if let Err(err) = app.emit_to("main", "open-cli-file", file) {
                    log::error!("Failed to forward command-line file: {err}");
                }
            }
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_deep_link::init())
        // Don't restore visibility: the window stays hidden until the frontend
        // has rendered (see close_splashscreen), avoiding a white flash.
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::all()
                        & !tauri_plugin_window_state::StateFlags::VISIBLE,
                )
                .build(),
        )
        .plugin(tauri_plugin_process::init())
        .plugin(
            tauri_plugin_log::Builder::default()
                .targets(log_targets.map(Target::new))
                .level(LevelFilter::Info)
                .build(),
        )
        .invoke_handler(specta_builder.invoke_handler())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_os::init())
        .manage(AppState::default())
        .setup(move |app| {
            log::info!("Setting up application");

            let resource_dir = app
                .path()
                .resource_dir()
                .expect("failed to resolve application resource directory");
            let aixchess_extension_path = resource_dir.join("aixchess.duckdb_extension");
            // linuxdeploy rewrites ELF files under usr/lib, disturbing DuckDB's footer.
            #[cfg(target_os = "linux")]
            let aixchess_extension_path = if aixchess_extension_path.is_file() {
                aixchess_extension_path
            } else {
                resource_dir.join("../../libexec/en-croissant/aixchess.duckdb_extension")
            };
            let state = app.state::<AppState>();
            state.set_aixchess_extension_path(aixchess_extension_path);

            #[cfg(any(target_os = "linux", windows))]
            {
                use tauri_plugin_deep_link::DeepLinkExt;

                if let Err(err) = app.deep_link().register_all() {
                    log::warn!("Failed to register deep-link protocols: {err}");
                }
            }

            specta_builder.mount_events(app);

            #[cfg(target_os = "linux")]
            {
                let sound_dir = app
                    .path()
                    .resolve("sound", tauri::path::BaseDirectory::Resource)
                    .expect("failed to resolve sound resource directory");
                let port = sound::start_sound_server(sound_dir);
                app.manage(sound::SoundServerPort(port));
            }
            #[cfg(not(target_os = "linux"))]
            app.manage(sound::SoundServerPort(0));

            #[cfg(desktop)]
            app.handle().plugin(tauri_plugin_cli::init())?;

            #[cfg(desktop)]
            app.handle()
                .plugin(tauri_plugin_updater::Builder::new().build())?;

            log::info!("Finished rust initialization");

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { .. } = event {
                let state = app.state::<AppState>();
                state.kill_all_engines_sync();
            }
        });
}
