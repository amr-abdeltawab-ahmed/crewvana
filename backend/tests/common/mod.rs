//! The real router on a real database, with people made directly in it.
#![allow(dead_code)]

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use crewvana::{
    App, Config, router,
    service::{auth, secrets::Key},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use std::sync::LazyLock;
use tower::ServiceExt;
use uuid::Uuid;

pub const PASSWORD: &str = "correct-horse-battery";
/// Hashing is slow in a debug build, so it happens once.
static HASH: LazyLock<String> = LazyLock::new(|| auth::argon(PASSWORD).unwrap());

pub fn state(db: &PgPool, mail: bool) -> App {
    let config = Config {
        url: "http://crewvana.test".into(),
        trust_proxy: false,
        mail,
        key: Key::from_hex(&"ab".repeat(32)).unwrap(),
    };
    App::new(db.clone(), config)
}

pub fn app(db: &PgPool) -> Router {
    router(state(db, true), "no-web-app-here")
}

pub struct Answer {
    pub status: StatusCode,
    pub cookie: String,
    pub body: Value,
    pub text: String,
}

pub async fn send(
    app: &Router,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<Value>,
) -> Answer {
    let mut request = Request::builder().method(method).uri(path);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    if body.is_some() {
        request = request.header(header::CONTENT_TYPE, "application/json");
    }
    let body = body.map_or_else(Body::empty, |body| Body::from(body.to_string()));
    let response = app
        .clone()
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let cookie = response
        .headers()
        .get(header::SET_COOKIE)
        .map(|value| value.to_str().unwrap().to_owned())
        .unwrap_or_default();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    Answer {
        status,
        cookie,
        body: serde_json::from_slice(&bytes).unwrap_or_default(),
        text,
    }
}

/// A request by the person with this session; an empty session is a stranger.
pub async fn ask(
    app: &Router,
    session: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> Answer {
    send(app, method, path, &[("cookie", session)], body).await
}

pub fn company(email: &str) -> Value {
    json!({
        "company_name": "Sample Harbor Studio", "time_zone": "Africa/Cairo", "currency": "egp",
        "currency_decimals": 2, "work_days": [7, 1, 2, 3, 4], "email": email, "password": PASSWORD
    })
}

pub async fn set_up_company(db: &PgPool) {
    sqlx::query("INSERT INTO company VALUES (1, 'Sample Harbor Studio', 'Africa/Cairo', 'EGP', 2, '{1,2,3,4,7}', 'en', 2026)")
        .execute(db)
        .await
        .unwrap();
}

pub async fn user(db: &PgPool, email: &str, is_admin: bool, is_hr: bool) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO users (email, password_hash, is_admin, is_hr, locale)
         VALUES ($1, $2, $3, $4, 'en') RETURNING id",
    )
    .bind(email)
    .bind(HASH.as_str())
    .bind(is_admin)
    .bind(is_hr)
    .fetch_one(db)
    .await
    .unwrap()
}

pub async fn employee(db: &PgPool, name: &str, user: Option<Uuid>, manager: Option<Uuid>) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO employees (full_name, work_email, user_id, manager_id, hire_date)
         VALUES ($1, lower(replace($1, ' ', '.')) || '@example.com', $2, $3, '2026-01-05') RETURNING id",
    )
    .bind(name)
    .bind(user)
    .bind(manager)
    .fetch_one(db)
    .await
    .unwrap()
}

/// A fresh session, as a cookie.
pub async fn session(db: &PgPool, user: Uuid) -> String {
    let token = format!("{:032x}", rand::random::<u128>());
    sqlx::query("INSERT INTO sessions VALUES ($1, $2, now() + interval '1 hour')")
        .bind(auth::digest(&token))
        .bind(user)
        .execute(db)
        .await
        .unwrap();
    format!("crewvana_session={token}")
}

pub async fn count(db: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}
