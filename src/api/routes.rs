use axum::{
    Router,
    routing::{get, post, put, delete},
    extract::{State, Json, Path, Extension, Query},
    http::StatusCode,
    middleware,
    response::IntoResponse,
};
use std::sync::Arc;
use serde::{Deserialize, Serialize};

use crate::database::Database;
use crate::core::node::{Node, Visibility};
use crate::core::edge::Edge;
use crate::core::coordinate::Coordinate;
use crate::auth::{auth_middleware, AuthOwner};

#[derive(Deserialize)]
pub struct EdgeSpec {
    pub to: String,
    pub kind: String,
}

#[derive(Deserialize)]
pub struct CreateNodeRequest {
    pub address: String,
    pub kind: String,
    pub x: u8,
    pub y: u8,
    pub z: u8,
    pub q: u8,
    pub data: String,
    pub public: Option<bool>,
    /// Optional outgoing edges to create atomically alongside the node
    /// — see StorageEngine::insert_with_edges. Most application writes
    /// are "create this thing and link it to that thing"; this lets a
    /// client do it in one round trip instead of two.
    #[serde(default)]
    pub edges: Vec<EdgeSpec>,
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

/// Query params for GET /nodes. All optional — no filters returns every
/// node the requester can read (own + public), capped by `limit`.
#[derive(Deserialize)]
pub struct QueryParams {
    pub kind: Option<String>,
    pub owner: Option<String>,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

#[derive(Serialize)]
struct CreateNodeResponse {
    address: String,
    edges_created: Vec<Edge>,
}

#[derive(Serialize)]
struct CreateNodeError {
    error: String,
    edges_created_before_failure: Vec<Edge>,
}

pub fn create_router(db: Arc<Database>) -> Router {
    let protected = Router::new()
        .route("/node", post(create_node))
        .route("/node/:address", get(get_node))
        .route("/node/:address", put(update_node))
        .route("/node/:address", delete(delete_node))
        .route("/node/:address/owned", get(list_owned))
        .route("/nodes", get(query_nodes))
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

/// `owner` is never read from the request body — see `auth::AuthOwner`.
/// A client authenticates as whoever their token maps to and every
/// node/edge they create is owned by that identity.
async fn create_node(
    State(db): State<Arc<Database>>,
    Extension(AuthOwner(owner)): Extension<AuthOwner>,
    Json(payload): Json<CreateNodeRequest>,
) -> impl IntoResponse {
    let coordinate = Coordinate::new(payload.x, payload.y, payload.z, payload.q);
    let mut node = Node::new(coordinate, payload.address.clone(), payload.kind, owner);
    node.data = payload.data;
    if payload.public.unwrap_or(false) {
        node.visibility = Visibility::Public;
    }

    let address = node.address.clone();
    let edge_targets: Vec<(String, String)> =
        payload.edges.into_iter().map(|e| (e.to, e.kind)).collect();

    let mut engine = db.engine.write().expect("storage engine lock poisoned");
    match engine.insert_with_edges(node, edge_targets) {
        Ok(edges_created) => (
            StatusCode::CREATED,
            Json(CreateNodeResponse { address, edges_created }),
        )
            .into_response(),
        Err((e, edges_created_before_failure)) => (
            StatusCode::BAD_REQUEST,
            Json(CreateNodeError { error: e, edges_created_before_failure }),
        )
            .into_response(),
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

/// `PUT /node/:address` — enforces `can_write` (owner-only), then
/// re-inserts under the same address, which StorageEngine::insert
/// treats as an overwrite of the live value.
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

async fn list_owned(
    State(db): State<Arc<Database>>,
    Extension(AuthOwner(requester)): Extension<AuthOwner>,
) -> impl IntoResponse {
    let engine = db.engine.read().expect("storage engine lock poisoned");
    let owned: Vec<Node> = engine.nodes_by_owner(&requester).into_iter().cloned().collect();
    (StatusCode::OK, Json(owned)).into_response()
}

/// `GET /nodes?kind=Goal&owner=alice&limit=50&offset=0` — the route
/// that makes this usable like an application database instead of a
/// pure key-value store. `limit` defaults to 50 and is capped at 500 so
/// one request can't be used to walk the entire dataset; paginate with
/// `offset` for more.
async fn query_nodes(
    State(db): State<Arc<Database>>,
    Extension(AuthOwner(requester)): Extension<AuthOwner>,
    Query(params): Query<QueryParams>,
) -> impl IntoResponse {
    let limit = params.limit.unwrap_or(50).min(500);
    let offset = params.offset.unwrap_or(0);

    let engine = db.engine.read().expect("storage engine lock poisoned");
    let results: Vec<Node> = engine
        .query(params.kind.as_deref(), params.owner.as_deref(), &requester, limit, offset)
        .into_iter()
        .cloned()
        .collect();

    (StatusCode::OK, Json(results)).into_response()
}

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
