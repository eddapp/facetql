use axum::{
    extract::Request,
    http::{HeaderMap, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};
use std::collections::HashMap;
use std::sync::OnceLock;

/// Authenticated identity for the current request, attached to
/// request extensions by `auth_middleware` after a token is verified.
/// Handlers pull this instead of trusting a client-supplied `owner`
/// field, which was the biggest gap flagged in SECURITY_NOTES.md:
/// "the owner field on write is client-supplied, not derived from an
/// authenticated identity." With this in place, `owner` on every write
/// is whoever the token maps to, full stop — a client cannot write
/// data as anyone else no matter what they put in the request body.
#[derive(Debug, Clone)]
pub struct AuthOwner(pub String);

const DEV_TOKEN: &str = "dev-local-key-change-me";
const DEV_OWNER: &str = "dev";

/// Per-client token -> owner map, loaded once from `ENOCHIAN_TOKENS`.
///
/// Format: `token1:alice,token2:bob`. This is still the "static
/// token-to-owner-name map" the security notes described as the
/// starting point, not full JWT/refresh/revocation — but it closes the
/// specific gap called out as most urgent: no more single shared key
/// where anyone who has it can claim to be anyone.
///
/// If `ENOCHIAN_TOKENS` isn't set, falls back to one dev token mapped
/// to owner "dev", with a boot-time warning — mirrors how the old
/// single-key dev default worked, so local development doesn't need
/// any setup, but production is expected to set real tokens.
fn token_map() -> &'static HashMap<String, String> {
    static MAP: OnceLock<HashMap<String, String>> = OnceLock::new();
    MAP.get_or_init(|| {
        match std::env::var("ENOCHIAN_TOKENS") {
            Ok(raw) => raw
                .split(',')
                .filter_map(|pair| {
                    let mut parts = pair.splitn(2, ':');
                    let token = parts.next()?.trim().to_string();
                    let owner = parts.next()?.trim().to_string();
                    if token.is_empty() || owner.is_empty() {
                        None
                    } else {
                        Some((token, owner))
                    }
                })
                .collect(),
            Err(_) => {
                eprintln!(
                    "warning: ENOCHIAN_TOKENS not set — using a single dev token \
                     ('{DEV_TOKEN}' -> owner '{DEV_OWNER}'). Do not run production \
                     traffic against this."
                );
                HashMap::from([(DEV_TOKEN.to_string(), DEV_OWNER.to_string())])
            }
        }
    })
}

/// Verifies the `x-api-key` header against the token map and, on
/// success, attaches the resolved `AuthOwner` to the request before
/// passing it on. Handlers read `Extension<AuthOwner>` — see
/// `api/routes.rs`.
pub async fn auth_middleware(headers: HeaderMap, mut req: Request, next: Next) -> Response {
    let provided = headers.get("x-api-key").and_then(|v| v.to_str().ok());

    let owner = match provided.and_then(|key| token_map().get(key)) {
        Some(owner) => owner.clone(),
        None => {
            return (StatusCode::UNAUTHORIZED, "missing or invalid x-api-key header")
                .into_response();
        }
    };

    req.extensions_mut().insert(AuthOwner(owner));
    next.run(req).await
}
