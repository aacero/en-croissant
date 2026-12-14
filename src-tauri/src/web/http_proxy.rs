use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::net::IpAddr;

#[derive(Deserialize)]
pub struct HttpProxyRequest {
    pub url: String,
    #[serde(default = "default_method")]
    pub method: String,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default)]
    pub body: Option<String>,
}

fn default_method() -> String {
    "GET".to_string()
}

#[derive(Serialize)]
pub struct HttpProxyResponse {
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub body: String,
}

fn is_forbidden_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.is_unspecified()
                || v4.is_multicast()
                // Carrier-grade NAT / Tailscale 100.64.0.0/10
                || (v4.octets()[0] == 100 && (v4.octets()[1] & 0b1100_0000) == 64)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_forbidden_ip(IpAddr::V4(v4));
            }
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                // Unique local fc00::/7
                || (v6.segments()[0] & 0xfe00) == 0xfc00
                // Link-local fe80::/10
                || (v6.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

pub fn validate_proxy_url(raw: &str) -> Result<reqwest::Url, String> {
    let url = reqwest::Url::parse(raw).map_err(|e| format!("Invalid URL: {e}"))?;
    if url.scheme() != "https" {
        return Err("Only https:// URLs are permitted by /api/http".to_string());
    }
    let host = url
        .host_str()
        .ok_or_else(|| "URL missing host".to_string())?;
    if host.eq_ignore_ascii_case("localhost") || host.ends_with(".local") || host.ends_with(".ts.net") {
        return Err(format!("Blocked local/private host: {host}"));
    }
    if let Ok(ip) = host.trim_matches(|c| c == '[' || c == ']').parse::<IpAddr>() {
        if is_forbidden_ip(ip) {
            return Err(format!("Blocked private IP address: {ip}"));
        }
    }
    Ok(url)
}

const MAX_REDIRECTS: usize = 5;

async fn validate_url_and_dns(raw: &str) -> Result<reqwest::Url, (StatusCode, String)> {
    let url = validate_proxy_url(raw).map_err(|msg| (StatusCode::FORBIDDEN, msg))?;
    let host = url.host_str().unwrap_or_default();
    let port = url.port_or_known_default().unwrap_or(443);
    let addrs = tokio::net::lookup_host((host, port))
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, format!("DNS lookup failed: {e}")))?
        .collect::<Vec<_>>();
    if addrs.is_empty() || addrs.iter().any(|addr| is_forbidden_ip(addr.ip())) {
        return Err((
            StatusCode::FORBIDDEN,
            "Resolved address is private or forbidden".to_string(),
        ));
    }
    Ok(url)
}

fn resolve_redirect_url(base: &reqwest::Url, location: &str) -> Result<reqwest::Url, String> {
    let joined = base
        .join(location)
        .map_err(|e| format!("Invalid redirect location: {e}"))?;
    validate_proxy_url(joined.as_str())
}

pub async fn http_proxy(Json(req): Json<HttpProxyRequest>) -> Response {
    let mut current_url = match validate_url_and_dns(&req.url).await {
        Ok(u) => u,
        Err((status, msg)) => return (status, Json(json!({ "error": msg }))).into_response(),
    };

    let mut method = match reqwest::Method::from_bytes(req.method.to_ascii_uppercase().as_bytes()) {
        Ok(m) if matches!(m, reqwest::Method::GET | reqwest::Method::POST | reqwest::Method::HEAD) => m,
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "Unsupported HTTP method" })),
            )
                .into_response()
        }
    };

    // Disable automatic redirects and validate every hop manually so a remote
    // 301/302 cannot pivot to a private IP, loopback, or tailnet host.
    let client = match reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(30))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            )
                .into_response()
        }
    };

    let initial_host = current_url.host_str().unwrap_or_default().to_ascii_lowercase();
    let mut body_opt = req.body;

    for hop in 0..=MAX_REDIRECTS {
        let current_host = current_url.host_str().unwrap_or_default().to_ascii_lowercase();
        let same_host = current_host == initial_host;

        let mut builder = client.request(method.clone(), current_url.clone());
        for (k, v) in &req.headers {
            let lower = k.to_ascii_lowercase();
            if matches!(lower.as_str(), "host" | "connection" | "content-length") {
                continue;
            }
            if !same_host && matches!(lower.as_str(), "authorization" | "cookie") {
                continue;
            }
            builder = builder.header(k.as_str(), v.as_str());
        }
        if let Some(ref body) = body_opt {
            builder = builder.body(body.clone());
        }

        let res = match builder.send().await {
            Ok(r) => r,
            Err(e) => {
                return (
                    StatusCode::BAD_GATEWAY,
                    Json(json!({ "error": format!("Upstream request failed: {e}") })),
                )
                    .into_response()
            }
        };

        let status = res.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if let Some(loc_val) = res.headers().get(reqwest::header::LOCATION) {
                if let Ok(loc_str) = loc_val.to_str() {
                    if hop == MAX_REDIRECTS {
                        return (
                            StatusCode::BAD_GATEWAY,
                            Json(json!({ "error": "Too many redirects" })),
                        )
                            .into_response();
                    }
                    let next_url = match resolve_redirect_url(&current_url, loc_str) {
                        Ok(u) => u,
                        Err(msg) => {
                            return (StatusCode::FORBIDDEN, Json(json!({ "error": msg })))
                                .into_response()
                        }
                    };
                    current_url = match validate_url_and_dns(next_url.as_str()).await {
                        Ok(u) => u,
                        Err((st, msg)) => return (st, Json(json!({ "error": msg }))).into_response(),
                    };
                    if status == 303 || ((status == 301 || status == 302) && method == reqwest::Method::POST) {
                        method = reqwest::Method::GET;
                        body_opt = None;
                    }
                    continue;
                }
            }
        }

        let mut headers = HashMap::new();
        for (k, v) in res.headers() {
            if let Ok(val) = v.to_str() {
                headers.insert(k.as_str().to_string(), val.to_string());
            }
        }
        return match res.text().await {
            Ok(body) => (
                StatusCode::OK,
                Json(HttpProxyResponse {
                    status,
                    headers,
                    body,
                }),
            )
                .into_response(),
            Err(e) => (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": format!("Failed reading upstream body: {e}") })),
            )
                .into_response(),
        };
    }

    (
        StatusCode::BAD_GATEWAY,
        Json(json!({ "error": "Too many redirects" })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssrf_guard_blocks_private_and_non_https() {
        assert!(validate_proxy_url("https://lichess.org/api/account").is_ok());
        assert!(validate_proxy_url("https://api.chess.com/pub/player/hikaru").is_ok());
        assert!(validate_proxy_url("http://lichess.org/api/account").is_err());
        assert!(validate_proxy_url("https://127.0.0.1:8782/api/health").is_err());
        assert!(validate_proxy_url("https://100.64.0.1/secret").is_err());
        assert!(validate_proxy_url("https://169.254.169.254/latest/meta-data").is_err());
        assert!(validate_proxy_url("https://palatka.tail39fd85.ts.net:8782/").is_err());
        assert!(validate_proxy_url("file:///etc/passwd").is_err());
    }

    #[test]
    fn redirect_validation_allows_public_https_and_blocks_private_pivots() {
        let base = reqwest::Url::parse("https://www.encroissant.org/puzzle_databases").unwrap();
        let ok = resolve_redirect_url(&base, "https://encroissant.org/puzzle_databases").unwrap();
        assert_eq!(ok.as_str(), "https://encroissant.org/puzzle_databases");

        let rel = resolve_redirect_url(&base, "/v2/puzzle_databases").unwrap();
        assert_eq!(rel.as_str(), "https://www.encroissant.org/v2/puzzle_databases");

        assert!(resolve_redirect_url(&base, "http://encroissant.org/puzzle_databases").is_err());
        assert!(resolve_redirect_url(&base, "https://127.0.0.1:8782/api/health").is_err());
        assert!(resolve_redirect_url(&base, "https://100.64.0.1/").is_err());
        assert!(resolve_redirect_url(&base, "https://palatka.tail39fd85.ts.net:8782/").is_err());
    }
}
