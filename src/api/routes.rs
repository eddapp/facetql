use axum::{
    Router,
    routing::{get, post, put, delete},
    extract::{State, Json, Path, Extension},
    http::StatusCode,
    middleware,
    response::IntoResponse,
};
use std::sync::Arc;
use serde::Deserialize;

use crate::database::Database;
use crate::core::node::{Node, Visibility};
use crate::core::edge::Edge;
use crate::core::coordinate::Coordinate;
use crate::auth::{auth_middleware, AuthOwner};

#[derive(Deserialize)]
pub struct CreateNodeRequest {
    pub address: String,
    pub x: u8,
    pub y: u8,
    pub z: u8,
    pub q: u8,
    pub data: String,
    pub public: Option<bool>,
}

#[derive(Deserialize)]
pub struct UpdateNodeRequest {
    pub data: String,
    pub public: Option<bool>,
}

#[derive(Deserialize)]
pub struct CreateEdgeRequest {
    pub from: String,
    pub to: String,
    pub kind: String,
}

pub fn create_router(db: Arc<Database>) -> Router {
    let protected = Router::new()
        .route("/node", post(create_node))
        .route("/node/:address", get(get_node))
        .route("/node/:address", put(update_node))
        .route("/node/:address", delete(delete_node))
        .route("/node/:address/owned", get(list_owned))
        .route("/edge", post(create_edge))
        .route("/node/:address/edges/out", get(get_edges_out))
        .route("/node/:address/edges/in", get(get_edges_in))
        .route_layer(middleware::from_fn(auth_middleware))
        .with_state(db);

    Router::new().route("/", get(home)).merge(protected)
}

async fn home() -> String {
    "Enochian Online".to_string()
}

/// `owner` is no longer read from the request body — see
/// `auth::AuthOwner`. A client authenticates as whoever their token
/// maps to and every node they create is owned by that identity; there
/// is no way to create a node "as" someone else.
async fn create_node(
    State(db): State<Arc<Database>>,
    Extension(AuthOwner(owner)): Extension<AuthOwner>,
    Json(payload): Json<CreateNodeRequest>,
) -> impl IntoResponse {
    let coordinate = Coordinate::new(payload.x, payload.y, payload.z, payload.q);
    let mut node = Node::new(coordinate, payload.address.clone(), owner);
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

async fn get_node(
    State(db): State<Arc<Database>>,
    Path(address): Path<String>,
    Extension(AuthOwner(requester)): Extension<AuthOwner>,
) -> impl IntoResponse {
    let engine = db.engine.read().expect("storage engine lock poisoned");
    match engine.get(&address) {
        Some(node) if node.can_read(&requester) => {
            (StatusCode::OK, Json(node.clone())).into_response()
        }
        Some(_) => (StatusCode::FORBIDDEN, "not authorized to read this node").into_response(),
        None => (StatusCode::NOT_FOUND, "node not found").into_response(),
    }
}

/// New in this pass. `can_write` was defined back in the v0.1
/// checkpoint but nothing called it — there was no update route to
/// guard. This is that route: re-inserting under the same address
/// overwrites the live value (see StorageEngine::insert docs), but
/// only after the ownership check, and now `requester` comes from the
/// authenticated token rather than a header the client fully controls.
async fn update_node(
    State(db): State<Arc<Database>>,
    Path(address): Path<String>,
    Extension(AuthOwner(requester)): Extension<AuthOwner>,
    Json(payload): Json<UpdateNodeRequest>,
) -> impl IntoResponse {
    let mut engine = db.engine.write().expect("storage engine lock poisoned");

    let existing = match engine.get(&address) {
        Some(n) => n.clone(),
        None => return (StatusCode::NOT_FOUND, "node not found").into_response(),
    };

    if !existing.can_write(&requester) {
        return (StatusCode::FORBIDDEN, "not authorized to modify this node").into_response();
    }

    let mut updated = existing;
    updated.data = payload.data;
    if let Some(public) = payload.public {
        updated.visibility = if public { Visibility::Public } else { Visibility::Private };
    }

    match engine.insert(updated) {
        Ok(()) => (StatusCode::OK, "Node updated").into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

/// New in this pass — see `storage::tombstone` for why deletion is a
/// tombstone record rather than an in-place removal from the log.
async fn delete_node(
    State(db): State<Arc<Database>>,
    Path(address): Path<String>,
    Extension(AuthOwner(requester)): Extension<AuthOwner>,
) -> impl IntoResponse {
    let mut engine = db.engine.write().expect("storage engine lock poisoned");

    let existing = match engine.get(&address) {
        Some(n) => n.clone(),
        None => return (StatusCode::NOT_FOUND, "node not found").into_response(),
    };

    if !existing.can_write(&requester) {
        return (StatusCode::FORBIDDEN, "not authorized to delete this node").into_response();
    }

    match engine.delete(&address) {
        Ok(()) => (StatusCode::NO_CONTENT, "").into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

/// Every live node the requester owns. `:address` in the path is
/// unused (kept only so this can hang off the same `/node/:address/...`
/// family) — flagged here rather than silently ignored.
async fn list_owned(
    State(db): State<Arc<Database>>,
    Extension(AuthOwner(requester)): Extension<AuthOwner>,
) -> impl IntoResponse {
    let engine = db.engine.read().expect("storage engine lock poisoned");
    let owned: Vec<Node> = engine.nodes_by_owner(&requester).into_iter().cloned().collect();
    (StatusCode::OK, Json(owned)).into_response()
}

/// Creates a relationship between two nodes. Ownership is the edge
/// creator, from the authenticated token — same model as nodes. Both
/// endpoints must already exist (enforced in StorageEngine::insert_edge).
async fn create_edge(
    State(db): State<Arc<Database>>,
    Extension(AuthOwner(owner)): Extension<AuthOwner>,
    Json(payload): Json<CreateEdgeRequest>,
) -> impl IntoResponse {
    let edge = Edge::new(payload.from, payload.to, payload.kind, owner);

    let mut engine = db.engine.write().expect("storage engine lock poisoned");
    match engine.insert_edge(edge) {
        Ok(()) => (StatusCode::CREATED, "Edge created").into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e).into_response(),
    }
}

/// Outgoing edges are only returned if the requester can read the
/// source node — an edge list can leak the existence/kind of
/// relationships even if the target nodes themselves are private, so
/// it's gated the same way a node read is.
async fn get_edges_out(
    State(db): State<Arc<Database>>,
    Path(address): Path<String>,
    Extension(AuthOwner(requester)): Extension<AuthOwner>,
) -> impl IntoResponse {
    let engine = db.engine.read().expect("storage engine lock poisoned");
    match engine.get(&address) {
        Some(node) if node.can_read(&requester) => {
            (StatusCode::OK, Json(engine.edges_from(&address).to_vec())).into_response()
        }
        Some(_) => (StatusCode::FORBIDDEN, "not authorized to read this node's edges").into_response(),
        None => (StatusCode::NOT_FOUND, "node not found").into_response(),
    }
}

async fn get_edges_in(
    State(db): State<Arc<Database>>,
    Path(address): Path<String>,
    Extension(AuthOwner(requester)): Extension<AuthOwner>,
) -> impl IntoResponse {
    let engine = db.engine.read().expect("storage engine lock poisoned");
    match engine.get(&address) {
        Some(node) if node.can_read(&requester) => {
            (StatusCode::OK, Json(engine.edges_to(&address).to_vec())).into_response()
        }
        Some(_) => (StatusCode::FORBIDDEN, "not authorized to read this node's edges").into_response(),
        None => (StatusCode::NOT_FOUND, "node not found").into_response(),
    }
}
