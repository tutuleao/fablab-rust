mod api;
mod dates;
mod session;
mod static_files;
mod store;
mod supabase;

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

#[tokio::main]
async fn main() {
    let backend = store::Backend::load();
    let mode = backend.mode();
    let state = api::AppState {
        store: Arc::new(Mutex::new(backend)),
        http: reqwest::Client::new(),
    };
    let app = api::router(state);
    let port = std::env::var("PORT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(3000);
    let listener = tokio::net::TcpListener::bind(SocketAddr::from(([0, 0, 0, 0], port)))
        .await
        .expect("binding the port");
    println!("  Fab Lab (Rust) em http://localhost:{port} — banco: {mode}");
    axum::serve(listener, app).await.expect("serving");
}
