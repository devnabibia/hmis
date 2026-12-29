mod auth;
mod clinical;
mod http;
mod money;
mod totp;

use axum::routing::get;
use axum::Router;
use sqlx::postgres::PgPoolOptions;

#[tokio::main]
async fn main() {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
    let db = PgPoolOptions::new().max_connections(20).connect(&url).await.expect("database");
    let app = Router::new()
        .route("/health", get(|| async { "ok" }))
        .merge(auth::routes(&db))
        .merge(clinical::routes(&db))
        .merge(money::routes(&db))
        .layer(axum::extract::DefaultBodyLimit::max(1 << 20))
        .with_state(db);
    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080").await.expect("port");
    axum::serve(listener, app).await.expect("server");
}
