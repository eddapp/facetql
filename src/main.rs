mod api;
mod core;
mod storage;
mod rules;
mod database;

use api::routes::create_router;
use database::Database;

#[tokio::main]
async fn main() {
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
