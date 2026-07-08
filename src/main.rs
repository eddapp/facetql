mod api;
mod core;
mod storage;
mod rules;
mod database;

use api::routes::create_router;
use database::Database;
use storage::recovery;

#[tokio::main]
async fn main() {
    // Print what the WAL recorded before this boot. This is a status
    // readout for now, not real crash recovery yet — actual recovery
    // (replaying uncommitted WAL entries into storage) happens
    // implicitly via StorageEngine::load() reading enochian.data
    // directly, since every insert is durable before it returns.
    recovery::recover();

    let db = Database::new();

    let app = create_router(db);

    println!("Enochian Server Running on port 8080");
    println!(
        "Auth: requests to /node* require header 'x-api-key'. \
         Set ENOCHIAN_API_KEY env var in production — a dev default is used otherwise."
    );

    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080")
        .await
        .unwrap();

    axum::serve(listener, app).await.unwrap();
}
