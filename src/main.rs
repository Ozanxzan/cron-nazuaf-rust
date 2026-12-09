mod auth;
mod db;
mod handlers;
mod scheduler;

use axum::{
    response::Html,
    routing::{get, patch, post},
    Router,
};
use db::Db;
use handlers::AppState;
use std::net::SocketAddr;
use tower_http::trace::TraceLayer;

const INDEX_HTML: &str = include_str!("../original.html");

async fn index() -> Html<&'static str> {
    Html(INDEX_HTML)
}

fn resolve_db_path() -> String {
    let raw = std::env::var("DATABASE_URL")
        .or_else(|_| std::env::var("DB_PATH"))
        .unwrap_or_else(|_| "cron-nazuaf.db".to_string());
    raw.strip_prefix("sqlite://")
        .or_else(|| raw.strip_prefix("sqlite:"))
        .unwrap_or(&raw)
        .to_string()
}

#[tokio::main]
async fn main() {
    let host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3000);
    let db_path = resolve_db_path();

    let db = Db::open(&db_path).unwrap_or_else(|e| {
        eprintln!("Gagal membuka database '{}': {}", db_path, e);
        std::process::exit(1);
    });

    let http_client = scheduler::build_http_client();
    scheduler::spawn_scheduler(db.clone(), http_client.clone());

    let state = AppState {
        db,
        http_client,
        port,
    };

    let api_router = Router::new()
        .route("/auth/register", post(handlers::register))
        .route("/auth/login", post(handlers::login))
        .route("/auth/logout", post(handlers::logout))
        .route("/auth/forgot", post(handlers::forgot_password))
        .route("/auth/reset", post(handlers::reset_password))
        .route("/me", get(handlers::get_me))
        .route("/jobs", get(handlers::list_jobs).post(handlers::create_job))
        .route(
            "/jobs/:id",
            patch(handlers::patch_job).delete(handlers::delete_job),
        )
        .route("/jobs/:id/run", post(handlers::run_job_now))
        .route("/history", get(handlers::get_history))
        .route("/account/email", post(handlers::change_email))
        .route("/account/password", post(handlers::change_password))
        .route("/account/delete", post(handlers::delete_account));

    let app = Router::new()
        .route("/", get(index))
        .nest("/api", api_router)
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let addr: SocketAddr = format!("{}:{}", host, port)
        .parse()
        .unwrap_or_else(|e| {
            eprintln!("Alamat bind tidak valid ({}:{}): {}", host, port, e);
            std::process::exit(1);
        });

    println!(
        "Cron Nazuaf (Rust) berjalan di http://{} (db: {})",
        addr, db_path
    );

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .unwrap_or_else(|e| {
            eprintln!("Gagal bind ke {}: {}", addr, e);
            std::process::exit(1);
        });

    axum::serve(listener, app)
        .await
        .unwrap_or_else(|e| {
            eprintln!("Server error: {}", e);
            std::process::exit(1);
        });
}
