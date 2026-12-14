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

pub async fn http_proxy(Json(req): Json<HttpProxyRequest>) -> Response {
    let url = match validate_proxy_url(&req.url) {
        Ok(u) => u,
        Err(msg) => return (StatusCode::FORBIDDEN, Json(json!({ "error": msg }))).into_response(),
    };

    // Resolve DNS and verify none of the target IPs are private/loopback/tailnet.
    let host = url.host_str().unwrap_or_default();
    let port = url.port_or_known_default().unwrap_or(443);
    let addrs = match tokio::net::lookup_host((host, port)).await {
        Ok(iter) => iter.collect::<Vec<_>>(),
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": format!("DNS lookup failed: {e}") })),
            )
                .into_response()
        }
    };
    if addrs.is_empty() || addrs.iter().any(|addr| is_forbidden_ip(addr.ip())) {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "Resolved address is private or forbidden" })),
        )
            .into_response();
    }

    let method = match reqwest::Method::from_bytes(req.method.to_ascii_uppercase().as_bytes()) {
        Ok(m) if matches!(m, reqwest::Method::GET | reqwest::Method::POST | reqwest::Method::HEAD) => m,
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "Unsupported HTTP method" })),
            )
                .into_response()
        }
    };

    // Disable automatic redirects so a remote 302 cannot pivot to a private IP.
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

    let mut builder = client.request(method, url);
    for (k, v) in &req.headers {
        let lower = k.to_ascii_lowercase();
        if matches!(lower.as_str(), "host" | "connection" | "content-length") {
            continue;
        }
        builder = builder.header(k.as_str(), v.as_str());
    }
    if let Some(body) = req.body {
        builder = builder.body(body);
    }

    match builder.send().await {
        Ok(res) => {
            let status = res.status().as_u16();
            let mut headers = HashMap::new();
            for (k, v) in res.headers() {
                if let Ok(val) = v.to_str() {
                    headers.insert(k.as_str().to_string(), val.to_string());
                }
            }
            match res.text().await {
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
            }
        }
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "error": format!("Upstream request failed: {e}") })),
        )
            .into_response(),
    }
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
}
