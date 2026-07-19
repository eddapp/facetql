mod api;
mod core;
mod storage;
mod rules;
mod database;
mod auth;
mod config;

use api::routes::create_router;
use database::Database;
use storage::recovery;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

/// EnochianDB — a standalone, coordinate-native database server.
///
/// Run without a subcommand to start the server (same behavior as
/// every prior checkpoint). `init` and `start` are explicit subcommands
/// for the install-and-run workflow (think `initdb` + `pg_ctl start`),
/// so `enochian init && enochian start` reads the same as the
/// PostgreSQL/MongoDB/Redis install experience this is meant to match.
#[derive(Parser)]
#[command(name = "enochian", version, about, long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,

    /// Where data files live. Defaults to ~/.enochian if unset.
    /// Also settable via ENOCHIAN_DATA_DIR.
    #[arg(long, global = true, env = "ENOCHIAN_DATA_DIR")]
    data_dir: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Command {
    /// Create the data directory and exit. Not required before `start`
    /// — `start` calls the same setup — but useful for scripting an
    /// install (mirrors `initdb`/`docker volume create` conventions
    /// people already expect from a real DBMS).
    Init,
    /// Start the server. This is also what running `enochian` with no
    /// subcommand does, for backward compatibility.
    Start {
        /// Port to listen on. Also settable via ENOCHIAN_PORT.
        #[arg(long, env = "ENOCHIAN_PORT", default_value_t = 8080)]
        port: u16,
    },
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();

    if let Some(dir) = cli.data_dir {
        config::set_data_dir(dir);
    }

    match cli.command {
        Some(Command::Init) => {
            config::ensure_data_dir().expect("failed to create data directory");
            println!("Initialized Enochian data directory at {}", config::data_dir().display());
        }
        Some(Command::Start { port }) => run_server(port).await,
        None => run_server(8080).await,
    }
}

async fn run_server(port: u16) {
    config::ensure_data_dir().expect("failed to create data directory");

    // Print what the WAL recorded before this boot. This is a status
    // readout for now, not real crash recovery yet — actual recovery
    // (replaying uncommitted WAL entries into storage) happens
    // implicitly via StorageEngine::load() reading enochian.data
    // directly, since every insert is durable before it returns.
    recovery::recover();

    let db = Database::new();
    let app = create_router(db);

    println!("Enochian Server Running on port {port}");
    println!("Data directory: {}", config::data_dir().display());
    println!(
        "Auth: requests to /node* and /edge* require header 'x-api-key', mapped to an \
         owner identity via ENOCHIAN_TOKENS (format: token1:alice,token2:bob). \
         A single dev token is used if ENOCHIAN_TOKENS is unset — do not run \
         production traffic against that."
    );

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port))
        .await
        .unwrap();

    axum::serve(listener, app).await.unwrap();
}
