use axum::{extract::Query, response::IntoResponse, routing::get, Extension, Router};
use log::info;
use oauth2::{
    basic::BasicClient, reqwest, AuthUrl, AuthorizationCode, ClientId, CsrfToken, EndpointNotSet,
    EndpointSet, PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, Scope, TokenResponse, TokenUrl,
};
use serde::Deserialize;
use std::{
    net::{SocketAddr, TcpListener},
    sync::Arc,
};
#[cfg(feature = "desktop")]
use crate::runtime::TauriRuntime;
use crate::{
    error::Error,
    runtime::SharedRuntime,
    AppState,
};

type LichessClient =
    BasicClient<EndpointSet, EndpointNotSet, EndpointNotSet, EndpointNotSet, EndpointSet>;

fn create_client(redirect_url: RedirectUrl) -> LichessClient {
    let client_id = ClientId::new("org.encroissant.app".to_string());
    let auth_url = AuthUrl::new("https://lichess.org/oauth".to_string());
    let token_url = TokenUrl::new("https://lichess.org/api/token".to_string());

    BasicClient::new(client_id)
        .set_auth_uri(auth_url.unwrap())
        .set_token_uri(token_url.unwrap())
        .set_redirect_uri(redirect_url)
}

fn get_available_addr() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);

    addr
}

#[derive(Clone)]
pub struct AuthState {
    pub csrf_token: CsrfToken,
    pub pkce: Arc<(PkceCodeChallenge, String)>,
    pub client: Arc<LichessClient>,
    pub socket_addr: SocketAddr,
}

impl Default for AuthState {
    fn default() -> Self {
        let (pkce_code_challenge, pkce_code_verifier) = PkceCodeChallenge::new_random_sha256();
        let socket_addr = get_available_addr();
        let redirect_url = format!("http://{socket_addr}/callback");
        AuthState {
            csrf_token: CsrfToken::new_random(),
            pkce: Arc::new((
                pkce_code_challenge,
                PkceCodeVerifier::secret(&pkce_code_verifier).to_string(),
            )),
            client: Arc::new(create_client(RedirectUrl::new(redirect_url).unwrap())),
            socket_addr,
        }
    }
}

pub async fn authenticate_impl(
    username: String,
    state: &AppState,
    rt: SharedRuntime,
) -> Result<(), Error> {
    info!("Authenticating user {}", username);
    let (auth_url, _) = state
        .auth
        .client
        .authorize_url(|| state.auth.csrf_token.clone())
        .add_scope(Scope::new("preference:read".to_string()))
        .add_extra_param("username", username)
        .set_pkce_challenge(state.auth.pkce.0.clone())
        .url();
    rt.open_url(auth_url.as_str())?;
    let auth = state.auth.clone();
    let _server_handle = tokio::spawn(async move { run_server(auth, rt).await });
    Ok(())
}

#[cfg(feature = "desktop")]
#[tauri::command]
#[specta::specta]
pub async fn authenticate(
    username: String,
    state: tauri::State<'_, AppState>,
    app: tauri::AppHandle,
) -> Result<(), Error> {
    authenticate_impl(username, &state, TauriRuntime::shared(app)).await
}

#[derive(Deserialize)]
struct CallbackQuery {
    code: AuthorizationCode,
    state: CsrfToken,
}

#[derive(Clone)]
struct OAuthCallbackCtx {
    auth: AuthState,
    rt: SharedRuntime,
}

async fn authorize(
    ctx: Extension<OAuthCallbackCtx>,
    query: Query<CallbackQuery>,
) -> impl IntoResponse {
    let auth = &ctx.auth;

    if query.state.secret() != auth.csrf_token.secret() {
        println!("Suspected Man in the Middle attack!");
        return "authorized".to_string(); // never let them know your next move
    }

    let http_client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("OAuth HTTP client should build");
    let token = auth
        .client
        .exchange_code(query.code.clone())
        .set_pkce_verifier(PkceCodeVerifier::new(auth.pkce.1.clone()))
        .request_async(&http_client)
        .await
        .unwrap();

    let access_token = token.access_token().secret();
    let _ = ctx
        .rt
        .emit_json("access_token", serde_json::Value::String(access_token.to_string()));

    "authorized".to_string()
}

async fn run_server(auth: AuthState, rt: SharedRuntime) -> Result<(), axum::Error> {
    let addr = auth.socket_addr;
    let ctx = OAuthCallbackCtx { auth, rt };
    let app = Router::new()
        .route("/callback", get(authorize))
        .layer(Extension(ctx));

    let _ = axum::Server::bind(&addr)
        .serve(app.into_make_service())
        .await;

    Ok(())
}
