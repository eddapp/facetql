use axum::{
    Router,
    routing::{get, post},
    extract::{State, Json, Path},
    http::{Request, StatusCode, HeaderMap},
    middleware::{self, Next},
    response::{Response, IntoResponse},
    body::Body,
};
use std::sync::Arc;
use serde::Deserialize;

use crate::database::Database;
use crate::core::node::{Node, Visibility};
use crate::core::coordinate::Coordinate;

/// Only used if ENOCHIAN_API_KEY isn't set — meant for local dev only.
/// Printed as a warning on boot; never assume this is safe in production.
const DEV_API_KEY: &str = "dev-local-key-change-me";

fn expected_api_key() -> String {
    std::env::var("ENOCHIAN_API_KEY").unwrap_or_else(|_| DEV_API_KEY.to_string())
}

/// Minimal auth gate: every request under /node* must carry a matching
/// x-api-key header. This is intentionally simple for v0.1 — a single
/// shared key, not per-client scoped/rotating tokens yet. See
/// SECURITY_NOTES.md for the upgrade path.
async fn auth_middleware(headers: HeaderMap, req: Request<Body>, next: Next) -> Response {
    let expected = expected_api_key();
    let provided = headers.get("x-api-key").and_then(|v| v.to_str().ok());

    match provided {
        Some(key) if key == expected => next.run(req).await,
        _ => (StatusCode::UNAUTHORIZED, "missing or invalid x-api-key header").into_response(),
    }
}

#[derive(Deserialize)]
pub struct CreateNodeRequest {
    pub address: String,
    pub x: u8,
    pub y: u8,
    pub z: u8,
    pub q: u8,
    pub data: String,
    pub owner: String,
    pub public: Option<bool>,
}

pub fn create_router(db: Arc<Database>) -> Router {
    let protected = Router::new()
        .route("/node", post(create_node))
        .route("/node/:address", get(get_node))
        .route_layer(middleware::from_fn(auth_middleware))
        .with_state(db);

    Router::new().route("/", get(home)).merge(protected)
}

async fn home() -> String {
    "Enochian Online".to_string()
}

async fn create_node(
    State(db): State<Arc<Database>>,
    Json(payload): Json<CreateNodeRequest>,
) -> impl IntoResponse {
    let coordinate = Coordinate::new(payload.x, payload.y, payload.z, payload.q);
    let mut node = Node::new(coordinate, payload.address.clone(), payload.owner.clone());
    node.data = payload.data;
    if payload.public.unwrap_or(false) {
        node.visibility = Visibility::Public;
    }

    let mut engine = db.engine.write().expect("storage engine lock poisoned");
    match engine.insert(node) {
        Ok(()) => (StatusCode::CREATED, "Node created").into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

/// Requester identity for a read, passed via x-requester header.
/// This is a stand-in for real per-client identity (see
/// SECURITY_NOTES.md) — good enough to make can_read() enforceable
/// and testable now, not a finished auth system.
async fn get_node(
    State(db): State<Arc<Database>>,
    Path(address): Path<String>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let requester = headers
        .get("x-requester")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();

    let engine = db.engine.read().expect("storage engine lock poisoned");
    match engine.get(&address) {
        Some(node) if node.can_read(&requester) => {
            (StatusCode::OK, Json(node.clone())).into_response()
        }
        Some(_) => (StatusCode::FORBIDDEN, "not authorized to read this node").into_response(),
        None => (StatusCode::NOT_FOUND, "node not found").into_response(),
    }
}
