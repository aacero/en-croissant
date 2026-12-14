use axum::{
    body::Body,
    http::{header, HeaderMap, HeaderValue, Method, Request, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use rand::{rngs::OsRng, RngCore};
use serde_json::json;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct SecurityConfig {
    pub host: String,
    pub allowed_hosts: Vec<String>,
    pub allowed_origins: Vec<String>,
    pub auth_token: String,
}

#[derive(Clone, Debug)]
struct ParsedAuthority {
    host_only: String,
    authority: String,
}

#[derive(Clone, Debug)]
struct ParsedOrigin {
    normalized: String,
    auth: ParsedAuthority,
}

#[derive(Clone, Debug)]
pub struct SecurityGuard {
    allowed_hosts: Vec<String>,
    allowed_origins: Vec<String>,
    auth_token: String,
}

pub fn generate_session_token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    let mut hex = String::with_capacity(64);
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for b in bytes {
        hex.push(HEX[(b >> 4) as usize] as char);
        hex.push(HEX[(b & 0x0f) as usize] as char);
    }
    hex
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let a = a.as_bytes();
    let b = b.as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn parse_authority(raw: &str) -> Option<ParsedAuthority> {
    let s = raw.trim().to_ascii_lowercase();
    if s.is_empty() {
        return None;
    }
    if s.bytes()
        .any(|c| c.is_ascii_whitespace() || matches!(c, b'/' | b'?' | b'#' | b'@'))
    {
        return None;
    }

    if s.starts_with('[') {
        let close = s.find(']')?;
        if close <= 1 {
            return None;
        }
        let host_only = s[1..close].to_string();
        if close + 1 < s.len() {
            let rest = &s[close + 1..];
            let port = rest.strip_prefix(':')?;
            if port.is_empty() || !port.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
        }
        return Some(ParsedAuthority {
            host_only,
            authority: s,
        });
    }

    match s.find(':') {
        None => Some(ParsedAuthority {
            host_only: s.clone(),
            authority: s,
        }),
        Some(colon) => {
            if colon == 0 || colon + 1 >= s.len() || s[colon + 1..].contains(':') {
                return None;
            }
            let port = &s[colon + 1..];
            if !port.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            Some(ParsedAuthority {
                host_only: s[..colon].to_string(),
                authority: s,
            })
        }
    }
}

fn parse_origin(raw: &str) -> Option<ParsedOrigin> {
    let s = raw.trim().to_ascii_lowercase();
    let (scheme, rest) = if let Some(r) = s.strip_prefix("http://") {
        ("http://", r)
    } else if let Some(r) = s.strip_prefix("https://") {
        ("https://", r)
    } else {
        return None;
    };
    let auth = parse_authority(rest)?;
    let normalized = format!("{scheme}{}", auth.authority);
    Some(ParsedOrigin { normalized, auth })
}

fn is_loopback_name(host_only: &str) -> bool {
    matches!(host_only, "127.0.0.1" | "localhost" | "::1")
}

fn html_escape_attr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

pub fn inject_meta_token(html: &str, token: &str) -> String {
    if token.is_empty() {
        return html.to_string();
    }
    let meta = format!(
        "<meta name=\"en-croissant-web-token\" content=\"{}\" />",
        html_escape_attr(token)
    );
    let lower = html.to_ascii_lowercase();
    if let Some(pos) = lower.find("</head>") {
        let mut out = String::with_capacity(html.len() + meta.len() + 8);
        out.push_str(&html[..pos]);
        out.push_str("  ");
        out.push_str(&meta);
        out.push('\n');
        out.push_str(&html[pos..]);
        out
    } else {
        format!("{meta}\n{html}")
    }
}

fn forbidden(msg: &str) -> Response {
    (StatusCode::FORBIDDEN, Json(json!({ "error": msg }))).into_response()
}

fn header_str<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}

fn query_param(query: Option<&str>, key: &str) -> Option<String> {
    let query = query?;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(v.to_string());
            }
        }
    }
    None
}

impl SecurityGuard {
    pub fn new(cfg: SecurityConfig) -> Self {
        let mut allowed_hosts = Vec::new();
        let bind_host = cfg.host.trim().to_ascii_lowercase();
        if !bind_host.is_empty() && !matches!(bind_host.as_str(), "0.0.0.0" | "::" | "[::]") {
            let norm_bind = if bind_host.contains(':') && !bind_host.starts_with('[') {
                format!("[{bind_host}]")
            } else {
                bind_host
            };
            if let Some(parsed) = parse_authority(&norm_bind) {
                allowed_hosts.push(parsed.host_only);
            }
        }
        for h in &cfg.allowed_hosts {
            if let Some(parsed) = parse_authority(h) {
                if parsed.authority != parsed.host_only {
                    allowed_hosts.push(parsed.authority);
                }
                allowed_hosts.push(parsed.host_only);
            }
        }

        let mut allowed_origins = Vec::new();
        for o in &cfg.allowed_origins {
            if let Some(parsed) = parse_origin(o) {
                allowed_origins.push(parsed.normalized);
            }
        }

        Self {
            allowed_hosts,
            allowed_origins,
            auth_token: cfg.auth_token,
        }
    }

    pub fn token(&self) -> &str {
        &self.auth_token
    }

    pub fn is_allowed_host(&self, host_header: &str) -> bool {
        let Some(parsed) = parse_authority(host_header) else {
            return false;
        };
        if is_loopback_name(&parsed.host_only) {
            return true;
        }
        self.allowed_hosts
            .iter()
            .any(|allowed| parsed.authority == *allowed || parsed.host_only == *allowed)
    }

    pub fn is_allowed_origin(&self, origin_header: &str, host_header: &str) -> bool {
        let Some(origin) = parse_origin(origin_header) else {
            return false;
        };
        if self.allowed_origins.iter().any(|a| a == &origin.normalized) {
            return true;
        }
        let Some(host) = parse_authority(host_header) else {
            return false;
        };
        origin.auth.authority == host.authority
    }

    fn has_valid_token(&self, method: &Method, path: &str, query: Option<&str>, headers: &HeaderMap) -> bool {
        if self.auth_token.is_empty() {
            return true;
        }

        if let Some(tok) = header_str(headers, "x-session-token") {
            if constant_time_eq(tok.trim(), &self.auth_token) {
                return true;
            }
        }

        if let Some(auth) = header_str(headers, "authorization") {
            let trimmed = auth.trim();
            if trimmed.len() > 7 && trimmed[..7].eq_ignore_ascii_case("bearer ") {
                if constant_time_eq(trimmed[7..].trim(), &self.auth_token) {
                    return true;
                }
            }
        }

        // Browser EventSource, <audio>, and <img> elements cannot send custom headers;
        // accept ?token= strictly on the read-only SSE and asset endpoints.
        if *method == Method::GET && matches!(path, "/api/events" | "/api/asset") {
            if let Some(tok) = query_param(query, "token") {
                if constant_time_eq(&tok, &self.auth_token) {
                    return true;
                }
            }
        }

        false
    }

    pub fn check_request(
        &self,
        method: &Method,
        path: &str,
        query: Option<&str>,
        headers: &HeaderMap,
    ) -> Result<(), Response> {
        let is_api = path.starts_with("/api/");
        let allow_top_level_nav = !is_api || path == "/api/oauth/callback";

        let host_header = header_str(headers, "host")
            .ok_or_else(|| forbidden("Missing Host header"))?;
        if !self.is_allowed_host(host_header) {
            return Err(forbidden("Forbidden Host header"));
        }

        let origin_in_allowlist = header_str(headers, "origin")
            .and_then(parse_origin)
            .is_some_and(|o| self.allowed_origins.iter().any(|a| a == &o.normalized));

        if let Some(sfs) = header_str(headers, "sec-fetch-site") {
            if sfs.trim().eq_ignore_ascii_case("cross-site") && !origin_in_allowlist {
                let is_top_level_doc_nav = allow_top_level_nav
                    && *method == Method::GET
                    && header_str(headers, "sec-fetch-mode")
                        .is_some_and(|v| v.trim().eq_ignore_ascii_case("navigate"))
                    && header_str(headers, "sec-fetch-dest")
                        .is_some_and(|v| v.trim().eq_ignore_ascii_case("document"));
                if !is_top_level_doc_nav {
                    return Err(forbidden("Cross-site request blocked"));
                }
            }
        }

        if let Some(origin) = header_str(headers, "origin") {
            if !self.is_allowed_origin(origin, host_header) {
                return Err(forbidden("Forbidden Origin header"));
            }
        }

        if is_api {
            // Unauthenticated safe health probe and OAuth browser redirect callback
            if *method == Method::GET && matches!(path, "/api/health" | "/api/oauth/callback") {
                return Ok(());
            }
            if !self.has_valid_token(method, path, query, headers) {
                return Err(forbidden("Missing or invalid session token"));
            }
        }

        Ok(())
    }
}

pub async fn security_middleware(
    axum::extract::State(guard): axum::extract::State<Arc<SecurityGuard>>,
    req: Request<Body>,
    next: Next<Body>,
) -> Response {
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let query = req.uri().query().map(|q| q.to_string());

    if let Err(resp) = guard.check_request(&method, &path, query.as_deref(), req.headers()) {
        return resp;
    }

    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(
        header::X_FRAME_OPTIONS,
        HeaderValue::from_static("DENY"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("same-origin"),
    );
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_guard() -> SecurityGuard {
        SecurityGuard::new(SecurityConfig {
            host: "127.0.0.1".into(),
            allowed_hosts: vec!["palatka.tail39fd85.ts.net".into()],
            allowed_origins: vec![],
            auth_token: "secret-token-123".into(),
        })
    }

    fn headers_with(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (k, v) in pairs {
            map.insert(
                header::HeaderName::from_bytes(k.as_bytes()).unwrap(),
                HeaderValue::from_str(v).unwrap(),
            );
        }
        map
    }

    #[test]
    fn host_validation_blocks_dns_rebinding_and_allows_tailscale_host() {
        let g = test_guard();
        assert!(g.is_allowed_host("127.0.0.1:8782"));
        assert!(g.is_allowed_host("localhost:8782"));
        assert!(g.is_allowed_host("[::1]:8782"));
        assert!(g.is_allowed_host("palatka.tail39fd85.ts.net:8782"));
        assert!(g.is_allowed_host("palatka.tail39fd85.ts.net"));
        assert!(!g.is_allowed_host("evil.example.com:8782"));
        assert!(!g.is_allowed_host(""));
    }

    #[test]
    fn fetch_metadata_allows_top_level_doc_nav_and_blocks_cross_site_api() {
        let g = test_guard();
        let nav_headers = headers_with(&[
            ("host", "palatka.tail39fd85.ts.net:8782"),
            ("sec-fetch-site", "cross-site"),
            ("sec-fetch-mode", "navigate"),
            ("sec-fetch-dest", "document"),
        ]);
        assert!(g.check_request(&Method::GET, "/", None, &nav_headers).is_ok());
        assert!(g
            .check_request(&Method::GET, "/api/health", None, &nav_headers)
            .is_err());

        let api_headers = headers_with(&[
            ("host", "127.0.0.1:8782"),
            ("sec-fetch-site", "cross-site"),
            ("sec-fetch-mode", "cors"),
            ("x-session-token", "secret-token-123"),
        ]);
        assert!(g
            .check_request(&Method::POST, "/api/invoke/get_db_info", None, &api_headers)
            .is_err());
    }

    #[test]
    fn token_validation_enforced_on_api_and_query_only_on_sse_and_asset() {
        let g = test_guard();
        let base = headers_with(&[("host", "127.0.0.1:8782")]);
        assert!(g.check_request(&Method::GET, "/api/health", None, &base).is_ok());
        assert!(g
            .check_request(&Method::POST, "/api/invoke/memory_size", None, &base)
            .is_err());
        assert!(g
            .check_request(
                &Method::POST,
                "/api/invoke/memory_size",
                Some("token=secret-token-123"),
                &base
            )
            .is_err());
        assert!(g
            .check_request(
                &Method::GET,
                "/api/events",
                Some("token=secret-token-123"),
                &base
            )
            .is_ok());
        assert!(g
            .check_request(
                &Method::GET,
                "/api/asset",
                Some("path=foo&token=secret-token-123"),
                &base
            )
            .is_ok());

        let with_hdr = headers_with(&[
            ("host", "127.0.0.1:8782"),
            ("x-session-token", "secret-token-123"),
        ]);
        assert!(g
            .check_request(&Method::POST, "/api/invoke/memory_size", None, &with_hdr)
            .is_ok());
    }

    #[test]
    fn meta_token_injection_escapes_and_inserts_before_head_close() {
        let html = "<html><head><title>App</title></head><body></body></html>";
        let out = inject_meta_token(html, "abc123");
        assert!(out.contains("<meta name=\"en-croissant-web-token\" content=\"abc123\" />\n</head>"));
    }
}
