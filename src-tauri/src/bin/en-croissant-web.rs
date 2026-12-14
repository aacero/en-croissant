use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::Arc,
};

use en_croissant::{
    web::{build_router, security::generate_session_token, WebServerConfig},
    AppState,
};

fn print_help() {
    eprintln!(
        "en-croissant-web {} — Tauri-to-Web bridge for En Croissant

USAGE:
    en-croissant-web [OPTIONS]

OPTIONS:
    --host <IP>              Bind address (default: 127.0.0.1)
    --port <PORT>            Bind port (default: 8782)
    --data-dir <DIR>         Sandboxed data directory for DBs, PGNs, engines, settings
                             (default: ~/.local/share/org.encroissant.app)
    --docs-dir <DIR>         Optional writable documents directory (e.g. ~/Documents/EnCroissant);
                             defaults to <data-dir>/documents when omitted
    --resource-dir <DIR>     Directory containing aixchess.duckdb_extension, sound/, vision/
    --static-dir <DIR>       Directory containing built Vite web frontend (dist/)
    --engine-dir <DIR>       Additional read-only directory allowed for UCI engine binaries (repeatable)
    --allowed-host <HOST>    Additional allowed Host header, e.g. palatka.tail39fd85.ts.net (repeatable)
    --allowed-origin <URL>   Additional allowed Origin header (repeatable)
    --token <TOKEN>          Use a fixed session token instead of generating a random 256-bit token
    --no-token               Disable session token checks (for trusted loopback debugging only)
    --read-only              Open databases read-only and block all filesystem/DB write operations
    -h, --help               Show this help message",
        env!("CARGO_PKG_VERSION")
    );
}

fn default_data_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("org.encroissant.app");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".local/share/org.encroissant.app");
    }
    PathBuf::from("./en-croissant-data")
}

fn detect_resource_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            for candidate in [
                exe_dir.to_path_buf(),
                exe_dir.join("../lib/en-croissant"),
                PathBuf::from("/usr/lib/en-croissant"),
            ] {
                if candidate.join("aixchess.duckdb_extension").is_file() {
                    return candidate;
                }
            }
        }
    }
    PathBuf::from(".")
}

fn resolve_aix_extension(resource_dir: &Path) -> Option<PathBuf> {
    let candidates = [
        resource_dir.join("aixchess.duckdb_extension"),
        resource_dir.join("../aixchess.duckdb_extension"),
        PathBuf::from("aixchess.duckdb_extension"),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

fn parse_cli() -> Result<WebServerConfig, String> {
    let mut host = "127.0.0.1".to_string();
    let mut port: u16 = 8782;
    let mut data_dir = default_data_dir();
    let mut docs_dir: Option<PathBuf> = None;
    let mut resource_dir = detect_resource_dir();
    let mut static_dir = PathBuf::from("dist");
    let mut engine_dirs = Vec::new();
    let mut allowed_hosts = Vec::new();
    let mut allowed_origins = Vec::new();
    let mut explicit_token: Option<String> = None;
    let mut no_token = false;
    let mut read_only = false;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut next_val = |flag: &str| -> Result<String, String> {
            args.next()
                .ok_or_else(|| format!("Missing value for {flag}"))
        };
        match arg.as_str() {
            "-h" | "--help" => {
                print_help();
                std::process::exit(0);
            }
            "--host" => host = next_val("--host")?,
            "--port" => {
                let raw = next_val("--port")?;
                port = raw
                    .parse::<u16>()
                    .map_err(|_| format!("Invalid --port: {raw}"))?;
            }
            "--data-dir" => data_dir = PathBuf::from(next_val("--data-dir")?),
            "--docs-dir" => docs_dir = Some(PathBuf::from(next_val("--docs-dir")?)),
            "--resource-dir" => resource_dir = PathBuf::from(next_val("--resource-dir")?),
            "--static-dir" => static_dir = PathBuf::from(next_val("--static-dir")?),
            "--engine-dir" => engine_dirs.push(PathBuf::from(next_val("--engine-dir")?)),
            "--allowed-host" => allowed_hosts.push(next_val("--allowed-host")?),
            "--allowed-origin" => allowed_origins.push(next_val("--allowed-origin")?),
            "--token" => explicit_token = Some(next_val("--token")?),
            "--no-token" => no_token = true,
            "--read-only" => read_only = true,
            other => return Err(format!("Unknown argument: {other}")),
        }
    }

    let auth_token = if no_token {
        String::new()
    } else {
        explicit_token.unwrap_or_else(generate_session_token)
    };

    Ok(WebServerConfig {
        host,
        port,
        data_dir,
        docs_dir,
        resource_dir,
        static_dir,
        engine_dirs,
        allowed_hosts,
        allowed_origins,
        auth_token,
        read_only,
    })
}

#[tokio::main]
async fn main() {
    let cfg = match parse_cli() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: {e}\nRun with --help for usage.");
            std::process::exit(2);
        }
    };

    let app_state = Arc::new(AppState::new_with_read_only(cfg.read_only));
    if let Some(ext) = resolve_aix_extension(&cfg.resource_dir) {
        app_state.set_aixchess_extension_path(ext.clone());
        eprintln!("[en-croissant-web] aixchess extension: {}", ext.display());
    } else {
        eprintln!(
            "[en-croissant-web] warning: aixchess.duckdb_extension not found under {}",
            cfg.resource_dir.display()
        );
    }

    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    let (router, _guard) = match build_router(&cfg, app_state.clone(), shutdown_rx) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[en-croissant-web] failed to initialize server: {e}");
            std::process::exit(1);
        }
    };

    let addr: SocketAddr = format!("{}:{}", cfg.host, cfg.port)
        .parse()
        .unwrap_or_else(|e| {
            eprintln!("[en-croissant-web] invalid bind address {}:{}: {e}", cfg.host, cfg.port);
            std::process::exit(2);
        });

    eprintln!("[en-croissant-web] listening on http://{addr}");
    eprintln!("[en-croissant-web] data-dir:     {}", cfg.data_dir.display());
    if let Some(docs) = &cfg.docs_dir {
        eprintln!("[en-croissant-web] docs-dir:     {}", docs.display());
    }
    eprintln!("[en-croissant-web] resource-dir: {}", cfg.resource_dir.display());
    eprintln!("[en-croissant-web] static-dir:   {}", cfg.static_dir.display());
    eprintln!("[en-croissant-web] read-only:    {}", cfg.read_only);

    let cleanup_state = app_state.clone();
    let server = axum::Server::bind(&addr)
        .serve(router.into_make_service())
        .with_graceful_shutdown(async move {
            wait_for_shutdown_signal().await;
            eprintln!("[en-croissant-web] shutting down, stopping active engines...");
            let _ = shutdown_tx.send(true);
            cleanup_state.kill_all_engines_sync();
            // Guarantee exit even if a browser keeps an idle keep-alive socket open.
            tokio::spawn(async {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                std::process::exit(0);
            });
        });

    if let Err(e) = server.await {
        eprintln!("[en-croissant-web] server error: {e}");
        app_state.kill_all_engines_sync();
        std::process::exit(1);
    }
}

async fn wait_for_shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let mut sigterm = signal(SignalKind::terminate()).expect("failed to install SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = sigterm.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}
