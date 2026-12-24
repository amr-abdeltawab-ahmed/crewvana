mod common;

use std::collections::BTreeMap;

use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use sqlx::PgPool;
use tower::ServiceExt;

#[test]
fn every_language_has_the_same_keys() {
    let keys = |json: &str| {
        let texts: BTreeMap<String, String> = serde_json::from_str(json).unwrap();
        texts.into_keys().collect::<Vec<_>>()
    };
    assert_eq!(
        keys(include_str!("../locales/ar.json")),
        keys(include_str!("../locales/en.json"))
    );
}

#[sqlx::test]
async fn errors_are_in_the_language_asked_for(db: PgPool) {
    let app = common::app(&db);
    let request = Request::get("/api/me")
        .header("accept-language", "ar")
        .body(Body::empty())
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["error"]["code"], "unauthenticated");
    assert_eq!(body["error"]["message"], "سجّل الدخول للمتابعة.");
}
