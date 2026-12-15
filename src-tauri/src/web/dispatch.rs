use axum::{
    extract::{Path as AxumPath, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;

use crate::{
    chess::{self, AnalysisOptions, EngineOption, EngineOptions, GoMode},
    db::{self, GameQuery, PlayerQuery, TournamentQuery},
    error::Error,
    fs as app_fs,
    game::{self, GameConfig, PlayerConfig},
    is_bmi2_compatible_impl, lexer, memory_size_impl, oauth, opening, pgn, progress, puzzle,
    runtime::SharedRuntime,
    vision, AppState,
};

use super::http_proxy::validate_proxy_url;
use super::path_guard::{PathError, PathGuard};

#[derive(Clone)]
pub struct DispatchState {
    pub app_state: Arc<AppState>,
    pub runtime: SharedRuntime,
    pub path_guard: Arc<PathGuard>,
    pub oauth_store: Arc<oauth::WebOAuthStore>,
}

fn ok_json<T: serde::Serialize>(val: T) -> Response {
    match serde_json::to_value(val) {
        Ok(v) => (StatusCode::OK, Json(v)).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

fn err_resp(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(json!({ "error": msg.into() }))).into_response()
}

fn result_resp<T: serde::Serialize>(res: Result<T, Error>) -> Response {
    match res {
        Ok(v) => ok_json(v),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

fn path_err(e: PathError) -> Response {
    let status = match e {
        PathError::ReadOnly | PathError::OutsideSandbox(_) => StatusCode::FORBIDDEN,
        _ => StatusCode::BAD_REQUEST,
    };
    err_resp(status, e.to_string())
}

fn parse_args<T: for<'de> Deserialize<'de>>(body: Value) -> Result<T, Response> {
    serde_json::from_value(body)
        .map_err(|e| err_resp(StatusCode::BAD_REQUEST, format!("Invalid arguments: {e}")))
}

fn read_path(guard: &PathGuard, raw: &str) -> Result<PathBuf, Response> {
    guard.validate_read(std::path::Path::new(raw)).map_err(path_err)
}

fn write_path(guard: &PathGuard, raw: &str) -> Result<PathBuf, Response> {
    guard.validate_write(std::path::Path::new(raw)).map_err(path_err)
}

fn engine_path(guard: &PathGuard, raw: &str) -> Result<PathBuf, Response> {
    guard
        .validate_engine(std::path::Path::new(raw))
        .map_err(path_err)
}

fn path_to_string(p: PathBuf) -> String {
    p.to_string_lossy().into_owned()
}

pub async fn invoke_command(
    State(ctx): State<Arc<DispatchState>>,
    AxumPath(cmd): AxumPath<String>,
    headers: HeaderMap,
    body: Option<Json<Value>>,
) -> Response {
    let args = body.map(|Json(v)| v).unwrap_or_else(|| json!({}));
    let state = &ctx.app_state;
    let rt = &ctx.runtime;
    let guard = &ctx.path_guard;

    match cmd.as_str() {
        "close_splashscreen" => ok_json(Value::Null),

        "get_sound_server_port" => ok_json(0u16),

        "memory_size" => ok_json(memory_size_impl()),

        "is_bmi2_compatible" => ok_json(is_bmi2_compatible_impl()),

        "recognize_chess_image" => {
            #[derive(Deserialize)]
            struct Args {
                path: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let path = match read_path(guard, &a.path) {
                Ok(p) => path_to_string(p),
                Err(r) => return r,
            };
            match vision::recognize_chess_image_impl(rt.clone(), path).await {
                Ok(fen) => ok_json(fen),
                Err(e) => err_resp(StatusCode::BAD_REQUEST, e),
            }
        }

        "get_best_moves" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                id: String,
                engine: String,
                tab: String,
                go_mode: GoMode,
                options: EngineOptions,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let engine = match engine_path(guard, &a.engine) {
                Ok(p) => path_to_string(p),
                Err(r) => return r,
            };
            result_resp(
                chess::get_best_moves_impl(
                    a.id,
                    engine,
                    a.tab,
                    a.go_mode,
                    a.options,
                    rt.clone(),
                    state,
                )
                .await,
            )
        }

        "analyze_game" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                id: String,
                engine: String,
                go_mode: GoMode,
                options: AnalysisOptions,
                uci_options: Vec<EngineOption>,
            }
            let mut a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let engine = match engine_path(guard, &a.engine) {
                Ok(p) => path_to_string(p),
                Err(r) => return r,
            };
            if let Some(ref_db) = &a.options.reference_db {
                match read_path(guard, &ref_db.to_string_lossy()) {
                    Ok(p) => a.options.reference_db = Some(p),
                    Err(r) => return r,
                }
            }
            result_resp(
                chess::analyze_game_impl(
                    a.id,
                    engine,
                    a.go_mode,
                    a.options,
                    a.uci_options,
                    state,
                    rt.clone(),
                )
                .await,
            )
        }

        "cancel_analysis" => {
            #[derive(Deserialize)]
            struct Args {
                id: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            result_resp(chess::cancel_analysis_impl(a.id, state).await)
        }

        "stop_engine" => {
            #[derive(Deserialize)]
            struct Args {
                engine: String,
                tab: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            result_resp(chess::stop_engine_impl(a.engine, a.tab, state).await)
        }

        "kill_engine" => {
            #[derive(Deserialize)]
            struct Args {
                engine: String,
                tab: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            result_resp(chess::kill_engine_impl(a.engine, a.tab, state).await)
        }

        "kill_engines" => {
            #[derive(Deserialize)]
            struct Args {
                tab: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            result_resp(chess::kill_engines_impl(a.tab, state).await)
        }

        "stop_all_engines" => ok_json(state.stop_all_engines().await),

        "get_engine_logs" => {
            #[derive(Deserialize)]
            struct Args {
                engine: String,
                tab: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            result_resp(chess::get_engine_logs_impl(a.engine, a.tab, state).await)
        }

        "get_engine_config" => {
            #[derive(Deserialize)]
            struct Args {
                path: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let path = match engine_path(guard, &a.path) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(chess::get_engine_config(path).await)
        }

        "get_puzzle" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                file: String,
                min_rating: u16,
                max_rating: u16,
                theme: Option<String>,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match read_path(guard, &a.file) {
                Ok(p) => path_to_string(p),
                Err(r) => return r,
            };
            result_resp(puzzle::get_puzzle(file, a.min_rating, a.max_rating, a.theme))
        }

        "get_puzzle_db_info" => {
            #[derive(Deserialize)]
            struct Args {
                file: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match read_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(puzzle::get_puzzle_db_info(file).await)
        }

        "get_puzzle_themes" => {
            #[derive(Deserialize)]
            struct Args {
                file: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match read_path(guard, &a.file) {
                Ok(p) => path_to_string(p),
                Err(r) => return r,
            };
            result_resp(puzzle::get_puzzle_themes(file))
        }

        "get_themes_for_puzzle" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                file: String,
                puzzle_id: i32,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match read_path(guard, &a.file) {
                Ok(p) => path_to_string(p),
                Err(r) => return r,
            };
            result_resp(puzzle::get_themes_for_puzzle(file, a.puzzle_id))
        }

        "delete_puzzle_database" => {
            #[derive(Deserialize)]
            struct Args {
                file: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match write_path(guard, &a.file) {
                Ok(p) => path_to_string(p),
                Err(r) => return r,
            };
            result_resp(puzzle::delete_puzzle_database(file))
        }

        "search_opening_name" => {
            #[derive(Deserialize)]
            struct Args {
                query: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            result_resp(opening::search_opening_name(a.query).await)
        }

        "get_opening_from_fen" => {
            #[derive(Deserialize)]
            struct Args {
                fen: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            result_resp(opening::get_opening_from_fen(&a.fen))
        }

        "get_opening_from_fens" => {
            #[derive(Deserialize)]
            struct Args {
                fens: Vec<String>,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            result_resp(opening::get_opening_from_fens(a.fens))
        }

        "get_opening_from_name" => {
            #[derive(Deserialize)]
            struct Args {
                name: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            result_resp(opening::get_opening_from_name(&a.name))
        }

        "file_exists" => {
            #[derive(Deserialize)]
            struct Args {
                path: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let raw = std::path::Path::new(&a.path);
            let path = match guard.validate_read(raw).or_else(|_| guard.validate_engine(raw)) {
                Ok(p) => path_to_string(p),
                Err(r) => return path_err(r),
            };
            result_resp(app_fs::file_exists(path).await)
        }

        "get_file_metadata" => {
            #[derive(Deserialize)]
            struct Args {
                path: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let path = match read_path(guard, &a.path) {
                Ok(p) => path_to_string(p),
                Err(r) => return r,
            };
            result_resp(app_fs::get_file_metadata(path).await)
        }

        "set_file_as_executable" => {
            #[derive(Deserialize)]
            struct Args {
                path: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let path = match write_path(guard, &a.path) {
                Ok(p) => path_to_string(p),
                Err(r) => return r,
            };
            result_resp(app_fs::set_file_as_executable(path).await)
        }

        "download_file" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                id: String,
                url: String,
                path: String,
                token: Option<String>,
                finalize: Option<bool>,
                total_size: Option<u32>,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            if let Err(msg) = validate_proxy_url(&a.url) {
                return err_resp(StatusCode::FORBIDDEN, msg);
            }
            let path = match write_path(guard, &a.path) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(
                app_fs::download_file_impl(
                    a.id,
                    a.url,
                    path,
                    rt.clone(),
                    state,
                    a.token,
                    a.finalize,
                    a.total_size,
                )
                .await,
            )
        }

        "lex_pgn" => {
            #[derive(Deserialize)]
            struct Args {
                pgn: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            result_resp(lexer::lex_pgn(a.pgn).await)
        }

        "count_pgn_games" => {
            #[derive(Deserialize)]
            struct Args {
                file: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match read_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(pgn::count_pgn_games_impl(file, state).await)
        }

        "read_games" => {
            #[derive(Deserialize)]
            struct Args {
                file: String,
                start: i32,
                end: i32,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match read_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(pgn::read_games_impl(file, a.start, a.end, state).await)
        }

        "delete_game" => {
            #[derive(Deserialize)]
            struct Args {
                file: String,
                n: i32,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match write_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(pgn::delete_game_impl(file, a.n, state).await)
        }

        "write_game" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                file_path: String,
                n: i32,
                pgn: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file_path = match write_path(guard, &a.file_path) {
                Ok(p) => path_to_string(p),
                Err(r) => return r,
            };
            result_resp(pgn::write_game_impl(file_path, a.n, a.pgn, state).await)
        }

        "convert_pgn" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                files: Vec<String>,
                db_path: String,
                timestamp: Option<i32>,
                title: String,
                description: Option<String>,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let mut files = Vec::with_capacity(a.files.len());
            for f in &a.files {
                match read_path(guard, f) {
                    Ok(p) => files.push(p),
                    Err(r) => return r,
                }
            }
            let db_path = match write_path(guard, &a.db_path) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(
                db::convert_pgn_impl(files, db_path, a.timestamp, rt.clone(), a.title, a.description, state)
                    .await,
            )
        }

        "convert_legacy_database" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                file: String,
                dest_file: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match read_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            let dest_file = match write_path(guard, &a.dest_file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(db::convert_legacy_database_impl(file, dest_file, rt.clone()).await)
        }

        "get_db_info" => {
            #[derive(Deserialize)]
            struct Args {
                file: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match read_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(db::get_db_info_impl(file, state).await)
        }

        "get_games" => {
            #[derive(Deserialize)]
            struct Args {
                file: String,
                query: GameQuery,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match read_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(db::get_games_impl(file, a.query, state).await)
        }

        "search_position" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                file: String,
                query: GameQuery,
                tab_id: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match read_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(db::search_position_impl(file, a.query, a.tab_id, state).await)
        }

        "get_players" => {
            #[derive(Deserialize)]
            struct Args {
                file: String,
                query: PlayerQuery,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match read_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(db::get_players_impl(file, a.query, state).await)
        }

        "get_player" => {
            #[derive(Deserialize)]
            struct Args {
                file: String,
                id: i32,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match read_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(db::get_player_impl(file, a.id, state).await)
        }

        "get_tournaments" => {
            #[derive(Deserialize)]
            struct Args {
                file: String,
                query: TournamentQuery,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match read_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(db::get_tournaments_impl(file, a.query, state).await)
        }

        "get_players_game_info" => {
            #[derive(Deserialize)]
            struct Args {
                file: String,
                player: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match read_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(db::get_players_game_info_impl(file, a.player, state, rt.clone()).await)
        }

        "edit_db_info" => {
            #[derive(Deserialize)]
            struct Args {
                file: String,
                title: Option<String>,
                description: Option<String>,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match write_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(db::edit_db_info_impl(file, a.title, a.description, state).await)
        }

        "delete_db_game" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                file: String,
                game_id: i32,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match write_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(db::delete_db_game_impl(file, a.game_id, state).await)
        }

        "write_db_game" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                file: String,
                game_id: i32,
                pgn: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match write_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(db::write_db_game_impl(file, a.game_id, a.pgn, state).await)
        }

        "delete_database" => {
            #[derive(Deserialize)]
            struct Args {
                file: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match write_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(db::delete_database_impl(file, state).await)
        }

        "compact_database" => {
            #[derive(Deserialize)]
            struct Args {
                file: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match write_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(db::compact_database_impl(file, state).await)
        }

        "delete_duplicated_games" => {
            #[derive(Deserialize)]
            struct Args {
                file: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match write_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(db::delete_duplicated_games_impl(file, state).await)
        }

        "delete_empty_games" => {
            #[derive(Deserialize)]
            struct Args {
                file: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match write_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(db::delete_empty_games_impl(file, state).await)
        }

        "merge_players" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                file: String,
                player1_name: String,
                player2_name: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match write_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(db::merge_players_impl(file, a.player1_name, a.player2_name, state).await)
        }

        "export_to_pgn" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                file: String,
                dest_file: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match read_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            let dest_file = match write_path(guard, &a.dest_file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(db::export_to_pgn_impl(file, dest_file, state).await)
        }

        "collection_ids" => {
            #[derive(Deserialize)]
            struct Args {
                file: String,
                query: GameQuery,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match read_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(db::collection::collection_ids_impl(file, a.query, state).await)
        }

        "export_collection" => {
            #[derive(Deserialize)]
            struct Args {
                file: String,
                ids: Vec<i32>,
                destination: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match read_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            let dest = match write_path(guard, &a.destination) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(db::collection::export_collection_impl(file, a.ids, dest, state).await)
        }

        "copy_collection" => {
            #[derive(Deserialize)]
            struct Args {
                file: String,
                ids: Vec<i32>,
                destination: String,
                create: bool,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match read_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            let dest = match write_path(guard, &a.destination) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(
                db::collection::copy_collection_impl(file, a.ids, dest, a.create, state).await,
            )
        }

        "delete_collection" => {
            #[derive(Deserialize)]
            struct Args {
                file: String,
                ids: Vec<i32>,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let file = match write_path(guard, &a.file) {
                Ok(p) => p,
                Err(r) => return r,
            };
            result_resp(db::collection::delete_collection_impl(file, a.ids, state).await)
        }

        "authenticate" => {
            #[derive(Deserialize)]
            struct Args {
                username: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            let base_origin = headers
                .get("origin")
                .and_then(|v| v.to_str().ok())
                .map(|s| s.trim().trim_end_matches('/').to_string())
                .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
                .or_else(|| {
                    let host = headers.get("host")?.to_str().ok()?.trim();
                    let proto = headers
                        .get("x-forwarded-proto")
                        .and_then(|v| v.to_str().ok())
                        .map(|s| s.trim())
                        .filter(|s| *s == "http" || *s == "https")
                        .unwrap_or("http");
                    Some(format!("{proto}://{host}"))
                });
            let Some(origin) = base_origin else {
                return err_resp(
                    StatusCode::BAD_REQUEST,
                    "Unable to determine callback origin from request headers",
                );
            };
            let redirect_url = format!("{origin}/api/oauth/callback");
            result_resp(
                oauth::start_web_oauth(a.username, redirect_url, &ctx.oauth_store, rt.clone())
                    .await,
            )
        }

        "start_game" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                game_id: String,
                config: GameConfig,
            }
            let mut a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            if let PlayerConfig::Engine { ref mut path, .. } = a.config.white {
                match engine_path(guard, path) {
                    Ok(p) => *path = path_to_string(p),
                    Err(r) => return r,
                }
            }
            if let PlayerConfig::Engine { ref mut path, .. } = a.config.black {
                match engine_path(guard, path) {
                    Ok(p) => *path = path_to_string(p),
                    Err(r) => return r,
                }
            }
            if let Some(ref mut book) = a.config.opening_book {
                match read_path(guard, &book.path) {
                    Ok(p) => book.path = path_to_string(p),
                    Err(r) => return r,
                }
            }
            result_resp(game::start_game_impl(a.game_id, a.config, rt.clone(), state).await)
        }

        "get_game_state" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                game_id: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            result_resp(game::get_game_state_impl(a.game_id, state).await)
        }

        "make_game_move" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                game_id: String,
                uci: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            result_resp(game::make_game_move_impl(a.game_id, a.uci, rt.clone(), state).await)
        }

        "take_back_game_move" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                game_id: String,
                ply: Option<u32>,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            result_resp(game::take_back_game_move_impl(a.game_id, a.ply, rt.clone(), state).await)
        }

        "resign_game" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                game_id: String,
                color: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            result_resp(game::resign_game_impl(a.game_id, a.color, rt.clone(), state).await)
        }

        "abort_game" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                game_id: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            result_resp(game::abort_game_impl(a.game_id, state).await)
        }

        "get_game_engine_logs" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                game_id: String,
                color: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            result_resp(game::get_game_engine_logs_impl(a.game_id, a.color, state).await)
        }

        "get_progress" => {
            #[derive(Deserialize)]
            struct Args {
                id: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            ok_json(progress::get_progress_impl(a.id, state))
        }

        "clear_progress" => {
            #[derive(Deserialize)]
            struct Args {
                id: String,
            }
            let a: Args = match parse_args(args) {
                Ok(a) => a,
                Err(r) => return r,
            };
            progress::clear_progress_impl(a.id, state);
            ok_json(Value::Null)
        }

        _ => err_resp(
            StatusCode::NOT_FOUND,
            format!("Unknown command: {cmd}"),
        ),
    }
}
