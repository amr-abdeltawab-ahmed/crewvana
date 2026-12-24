mod common;

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{HeaderMap, Request, StatusCode},
};
use common::*;
use serde_json::Value;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

const PDF: &[u8] = b"%PDF-1.7 sample";

struct Got {
    status: StatusCode,
    headers: HeaderMap,
    bytes: Vec<u8>,
}

impl Got {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.bytes).unwrap_or_default()
    }
}

async fn call(app: &Router, session: &str, method: &str, path: &str, body: Vec<u8>) -> Got {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("cookie", session)
        .body(Body::from(body))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let (status, headers) = (response.status(), response.headers().clone());
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    Got {
        status,
        headers,
        bytes: bytes.to_vec(),
    }
}

struct World {
    app: Router,
    /// The documents of the subject.
    path: String,
    hr: String,
    own: String,
    manager: String,
    colleague: String,
}

async fn world(db: &PgPool) -> World {
    set_up_company(db).await;
    let mut ids: Vec<Uuid> = Vec::new();
    for name in ["hr", "own", "manager", "colleague"] {
        let email = format!("{name}@example.com");
        ids.push(user(db, &email, false, name == "hr").await);
    }
    let boss = employee(db, "Mona Boss", Some(ids[2]), None).await;
    let subject = employee(db, "Nour Subject", Some(ids[1]), Some(boss)).await;
    employee(db, "Karim Colleague", Some(ids[3]), None).await;
    World {
        app: app(db),
        path: format!("/api/employees/{subject}/documents"),
        hr: session(db, ids[0]).await,
        own: session(db, ids[1]).await,
        manager: session(db, ids[2]).await,
        colleague: session(db, ids[3]).await,
    }
}

/// Uploads as HR or the person, and gives the path of the new document.
async fn upload(world: &World, session: &str, query: &str) -> String {
    let path = format!("{}?{query}", world.path);
    let made = call(&world.app, session, "POST", &path, PDF.to_vec()).await;
    assert_eq!(made.status, StatusCode::CREATED, "{}", made.json());
    format!("/api/documents/{}", made.json()["id"].as_str().unwrap())
}

#[sqlx::test]
async fn documents_are_for_hr_and_the_person(db: PgPool) {
    let w = world(&db).await;
    let hidden = upload(&w, &w.hr, "category=identity&name=passport").await;
    let shared = upload(&w, &w.hr, "category=contract&name=contract.pdf&shared=true").await;
    let medical = upload(&w, &w.hr, "category=medical&name=note").await;
    let mine = upload(
        &w,
        &w.own,
        "category=other&name=%D8%B4%D9%87%D8%A7%D8%AF%D8%A9",
    )
    .await;

    for (who, status) in [(&w.manager, 404), (&w.colleague, 404)] {
        for (method, path) in [
            ("GET", &w.path),
            ("POST", &w.path),
            ("GET", &shared),
            ("DELETE", &shared),
        ] {
            let got = call(&w.app, who, method, path, PDF.to_vec()).await;
            assert_eq!(got.status.as_u16(), status, "{method} {path}");
        }
    }

    let list = call(&w.app, &w.own, "GET", &w.path, Vec::new())
        .await
        .json();
    assert_eq!(list.as_array().unwrap().len(), 3, "{list}");
    for (method, path, status) in [
        ("GET", &hidden, 404),
        ("DELETE", &hidden, 404),
        ("GET", &shared, 200),
        ("GET", &medical, 200),
        ("DELETE", &shared, 403),
        ("DELETE", &mine, 403),
    ] {
        let got = call(&w.app, &w.own, method, path, Vec::new()).await;
        assert_eq!(got.status.as_u16(), status, "{method} {path}");
    }

    let got = call(&w.app, &w.hr, "GET", &mine, Vec::new()).await;
    assert_eq!(got.bytes, PDF);
    assert_eq!(got.headers["content-type"], "application/pdf");
    assert_eq!(got.headers["x-content-type-options"], "nosniff");
    assert_eq!(got.headers["cache-control"], "no-store");
    assert_eq!(
        got.headers["content-disposition"],
        "attachment; filename=\"document.pdf\"; filename*=UTF-8''%D8%B4%D9%87%D8%A7%D8%AF%D8%A9.pdf"
    );
    // The person's own reading is not logged.
    let logged = "SELECT count(*) FROM audit_log WHERE action = 'document.downloaded'";
    assert_eq!(count(&db, logged).await, 1);
}

#[sqlx::test]
async fn only_pdf_png_and_jpeg_up_to_the_limit_are_kept(db: PgPool) {
    let w = world(&db).await;
    let path = format!("{}?category=other&name=scan.pdf", w.path);
    let sized = |size: usize| {
        let mut file = PDF.to_vec();
        file.resize(size, b' ');
        file
    };
    let limit = 10 * 1024 * 1024;
    for file in [b"<html></html>".to_vec(), Vec::new(), sized(limit + 1)] {
        let got = call(&w.app, &w.own, "POST", &path, file).await;
        assert_eq!(got.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(got.json()["error"]["fields"]["file"].is_string());
    }
    let stored = "SELECT count(*) FROM documents";
    assert_eq!(count(&db, stored).await, 0);
    let got = call(&w.app, &w.own, "POST", &path, sized(limit)).await;
    assert_eq!(got.status, StatusCode::CREATED, "{}", got.json());
    assert_eq!(count(&db, stored).await, 1);
}

#[sqlx::test]
async fn a_deleted_document_is_gone(db: PgPool) {
    let w = world(&db).await;
    let document = upload(&w, &w.own, "category=other&name=a").await;
    for (method, status) in [("DELETE", 204), ("GET", 404), ("DELETE", 404)] {
        let got = call(&w.app, &w.hr, method, &document, Vec::new()).await;
        assert_eq!(got.status.as_u16(), status, "{method}");
    }
    assert_eq!(count(&db, "SELECT count(*) FROM documents").await, 0);
    let logged = "SELECT count(*) FROM audit_log WHERE action = 'document.deleted'";
    assert_eq!(count(&db, logged).await, 1);
}

#[sqlx::test]
async fn uploads_at_once_stay_within_the_quota(db: PgPool) {
    let w = world(&db).await;
    sqlx::query(
        "INSERT INTO documents (employee_id, category, name, content_type, size, content, shared, uploaded_by)
         SELECT e.id, 'other', 'a.pdf', 'application/pdf', 1, 'a'::bytea, true, e.user_id
         FROM employees e, generate_series(1, 199) WHERE e.full_name = 'Nour Subject'",
    )
    .execute(&db)
    .await
    .unwrap();
    let path = format!("{}?category=other&name=b.pdf", w.path);
    let (a, b) = tokio::join!(
        call(&w.app, &w.hr, "POST", &path, PDF.to_vec()),
        call(&w.app, &w.own, "POST", &path, PDF.to_vec()),
    );
    let mut statuses = [a.status, b.status];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::CREATED, StatusCode::CONFLICT]);
    assert_eq!(count(&db, "SELECT count(*) FROM documents").await, 200);
}
