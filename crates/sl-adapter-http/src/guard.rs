//! Browser-facing request checks for `/api/*` (SEC-006, SEC-012).
//!
//! The API listens on a local port that any web page open in the same browser
//! can try to reach. Three checks keep those pages out:
//!
//! - **Content-Type**: a `POST` must be `application/json`. A cross-site form or
//!   `fetch` with a "simple" content type cannot send it without a CORS
//!   preflight, which the server refuses outside `--dev`.
//! - **Host**: only `localhost`, `127.0.0.1`, `[::1]`, the address the server is
//!   bound to and explicitly allowed names are served. A page on
//!   `evil.example` that re-points its DNS name at `127.0.0.1` (DNS rebinding)
//!   still sends `Host: evil.example` and is refused.
//! - **Origin**: when a browser sends one it must be this server's own origin
//!   (same authority as `Host`), or, with `--dev`, the Vite dev origins.

use crate::AppState;
use crate::error::forbidden_response;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use sl_app::error::AppError;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

/// Origins allowed with `HttpConfig::dev` (the Vite dev server).
pub(crate) const DEV_ORIGINS: [&str; 2] = ["http://localhost:5173", "http://127.0.0.1:5173"];

/// The host part of a `Host` header value, lower-case, IPv6 keeps its brackets.
fn host_name(authority: &str) -> String {
    let a = authority.trim().to_ascii_lowercase();
    if let Some(rest) = a.strip_prefix('[') {
        return match rest.find(']') {
            Some(end) => format!("[{}]", &rest[..end]),
            None => a,
        };
    }
    a.split(':').next().unwrap_or("").to_string()
}

fn is_ip_literal(host: &str) -> bool {
    host.parse::<Ipv4Addr>().is_ok()
        || host
            .strip_prefix('[')
            .and_then(|h| h.strip_suffix(']'))
            .is_some_and(|h| h.parse::<std::net::Ipv6Addr>().is_ok())
}

/// Whether `host` (a host name without port) may be served.
pub(crate) fn host_allowed(host: &str, bind: Option<SocketAddr>, extra: &[String]) -> bool {
    if matches!(host, "localhost" | "127.0.0.1" | "[::1]") {
        return true;
    }
    if extra.iter().any(|h| h.eq_ignore_ascii_case(host)) {
        return true;
    }
    if let Some(bind) = bind {
        let own = match bind.ip() {
            IpAddr::V4(ip) => ip.to_string(),
            IpAddr::V6(ip) => format!("[{ip}]"),
        };
        if host == own {
            return true;
        }
        // A LAN bind is reached by its IP, which a DNS name cannot spoof; names
        // other than the allowed ones are still refused.
        if !bind.ip().is_loopback() && is_ip_literal(host) {
            return true;
        }
    }
    false
}

fn origin_allowed(origin: &str, host_header: &str, dev: bool) -> bool {
    let own = |scheme: &str| format!("{scheme}://{}", host_header.trim().to_ascii_lowercase());
    let o = origin.trim().to_ascii_lowercase();
    o == own("http") || o == own("https") || (dev && DEV_ORIGINS.contains(&o.as_str()))
}

fn is_json(headers: &HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .is_some_and(|m| m.trim().eq_ignore_ascii_case("application/json"))
}

/// The middleware: runs before routing of every `/api/*` request.
pub(crate) async fn guard(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let headers = req.headers();
    let Some(host_header) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else {
        return forbidden_response(&AppError::forbidden("A Host header is required"));
    };
    if !host_allowed(
        &host_name(host_header),
        state.config.bind,
        &state.config.allowed_hosts,
    ) {
        return forbidden_response(&AppError::forbidden("This host name is not allowed"));
    }
    if let Some(origin) = headers.get(header::ORIGIN) {
        let ok = origin
            .to_str()
            .is_ok_and(|o| origin_allowed(o, host_header, state.config.dev));
        if !ok {
            return forbidden_response(&AppError::forbidden("This origin is not allowed"));
        }
    }
    // OPTIONS (preflight) is answered by the CORS layer, which only exists with
    // --dev; everything else that changes state must be JSON.
    if req.method() == Method::POST && !is_json(headers) {
        let err = AppError::invalid(
            "content-type",
            "UNSUPPORTED_MEDIA_TYPE",
            "Send the request as application/json",
        );
        let mut resp = crate::error::api_error_response(&err);
        *resp.status_mut() = StatusCode::UNSUPPORTED_MEDIA_TYPE;
        return resp.into_response();
    }
    next.run(req).await
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn host_names_are_parsed_without_ports() {
        assert_eq!(host_name("LocalHost:8787"), "localhost");
        assert_eq!(host_name("127.0.0.1"), "127.0.0.1");
        assert_eq!(host_name("[::1]:8787"), "[::1]");
        assert_eq!(host_name("evil.example:80"), "evil.example");
    }

    #[test]
    fn loopback_names_and_bind_address_are_allowed() {
        let bind: SocketAddr = "127.0.0.1:8787".parse().unwrap();
        for h in ["localhost", "127.0.0.1", "[::1]"] {
            assert!(host_allowed(h, Some(bind), &[]), "{h}");
        }
        assert!(!host_allowed("evil.example", Some(bind), &[]));
        assert!(!host_allowed("192.168.1.5", Some(bind), &[]));
        let lan: SocketAddr = "192.168.1.20:8787".parse().unwrap();
        assert!(host_allowed("192.168.1.20", Some(lan), &[]));
        assert!(host_allowed("192.168.1.99", Some(lan), &[]));
        assert!(!host_allowed("evil.example", Some(lan), &[]));
        assert!(host_allowed(
            "till.shop",
            Some(lan),
            &["till.shop".to_string()]
        ));
    }

    #[test]
    fn origin_must_match_host_or_dev_origin() {
        assert!(origin_allowed(
            "http://127.0.0.1:8787",
            "127.0.0.1:8787",
            false
        ));
        assert!(!origin_allowed(
            "http://evil.example",
            "127.0.0.1:8787",
            false
        ));
        assert!(!origin_allowed("null", "127.0.0.1:8787", false));
        assert!(!origin_allowed(
            "http://localhost:5173",
            "127.0.0.1:8787",
            false
        ));
        assert!(origin_allowed(
            "http://localhost:5173",
            "127.0.0.1:8787",
            true
        ));
    }
}
