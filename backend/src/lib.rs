pub mod controller;
pub mod model;
pub mod repository;
pub mod service;
pub mod worker;

use std::sync::Arc;

use axum::{Router, middleware, routing::get};
use sqlx::PgPool;
use tower_http::services::{ServeDir, ServeFile};

pub struct Config {
    /// Where people open the app; links in emails start with it.
    pub url: String,
    pub trust_proxy: bool,
    /// Whether an SMTP server is configured.
    pub mail: bool,
    pub key: service::secrets::Key,
}

#[derive(Clone)]
pub struct App {
    pub db: PgPool,
    pub config: Arc<Config>,
    pub attempts: Arc<service::auth::Attempts>,
}

impl App {
    pub fn new(db: PgPool, config: Config) -> Self {
        Self {
            db,
            config: Arc::new(config),
            attempts: Arc::default(),
        }
    }
}

pub fn openapi() -> utoipa::openapi::OpenApi {
    controller::api().split_for_parts().1
}

/// The API, its description, the health check and the built web app.
pub fn router(app: App, static_dir: &str) -> Router {
    let (api, document) = controller::api().split_for_parts();
    let index = ServeFile::new(format!("{static_dir}/index.html"));
    api.route("/api/openapi.json", get(|| async { axum::Json(document) }))
        .route(
            "/api/{*rest}",
            axum::routing::any(controller::http::not_found),
        )
        .route("/healthz", get(controller::http::health))
        .fallback_service(ServeDir::new(static_dir).fallback(index))
        .layer(middleware::from_fn(controller::http::protect))
        .with_state(app)
}
