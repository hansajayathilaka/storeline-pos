//! Bearer-token extraction from the `Authorization` header (backend plan §4.6).

use axum::extract::FromRequestParts;
use axum::http::header;
use axum::http::request::Parts;
use std::convert::Infallible;

/// The session token from `Authorization: Bearer <token>`, if present. A missing
/// or malformed header yields `None`; the service then returns `AUTH_REQUIRED`
/// for session commands (SEC-006). Public commands ignore it.
pub struct Bearer(pub Option<String>);

impl<S> FromRequestParts<S> for Bearer
where
    S: Send + Sync,
{
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Infallible> {
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer ").map(str::to_string));
        Ok(Self(token))
    }
}

/// Who is calling, for the session and audit `client` column: the peer address
/// (when the server provides it) and a shortened `User-Agent`.
pub struct ClientInfo(pub Option<String>);

impl<S> FromRequestParts<S> for ClientInfo
where
    S: Send + Sync,
{
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Infallible> {
        let peer = parts
            .extensions
            .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
            .map(|c| c.0.ip().to_string());
        let agent = parts
            .headers
            .get(header::USER_AGENT)
            .and_then(|v| v.to_str().ok())
            .map(|v| {
                v.chars()
                    .filter(|c| !c.is_control())
                    .take(80)
                    .collect::<String>()
            })
            .filter(|v| !v.is_empty());
        Ok(Self(match (peer, agent) {
            (Some(p), Some(a)) => Some(format!("{p} {a}")),
            (Some(p), None) => Some(p),
            (None, Some(a)) => Some(a),
            (None, None) => None,
        }))
    }
}
