//! Setup, sign-in, cross-site protection and sessions, through the real router and database.

mod common;

use axum::{Router, http::StatusCode};
use common::*;
use crewvana::{model::auth::NewPassword, service::auth};
use serde_json::json;
use sqlx::PgPool;

/// Sets the company up and returns the session cookie pair.
async fn set_up(app: &Router) -> String {
    let answer = send(
        app,
        "POST",
        "/api/setup",
        &[],
        Some(company("Owner@Example.com")),
    )
    .await;
    assert_eq!(answer.status, StatusCode::CREATED, "{}", answer.body);
    assert!(answer.cookie.contains("HttpOnly; SameSite=Lax"));
    answer.cookie.split(';').next().unwrap().to_owned()
}

async fn me(app: &Router, session: &str) -> StatusCode {
    ask(app, session, "GET", "/api/me", None).await.status
}

#[sqlx::test]
async fn setup_happens_once_even_when_two_arrive_together(db: PgPool) {
    let app = app(&db);
    let (first, second) = tokio::join!(
        send(
            &app,
            "POST",
            "/api/setup",
            &[],
            Some(company("a@example.com"))
        ),
        send(
            &app,
            "POST",
            "/api/setup",
            &[],
            Some(company("b@example.com"))
        ),
    );
    let mut statuses = [first.status, second.status];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::CREATED, StatusCode::CONFLICT]);

    let third = send(
        &app,
        "POST",
        "/api/setup",
        &[],
        Some(company("c@example.com")),
    )
    .await;
    assert_eq!(third.status, StatusCode::CONFLICT);
    assert_eq!(third.body["error"]["code"], "already_set_up");
    let users: i64 = sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(users, 1);
}

#[sqlx::test]
async fn invalid_setup_names_each_field_and_creates_nothing(db: PgPool) {
    let app = app(&db);
    let input = json!({
        "company_name": " ", "time_zone": "Mars/Olympus", "currency": "E1",
        "currency_decimals": 1, "work_days": [], "email": "nobody", "password": "short"
    });
    let answer = send(&app, "POST", "/api/setup", &[], Some(input)).await;
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(answer.body["error"]["fields"].as_object().unwrap().len(), 7);
    let state = send(&app, "GET", "/api/setup", &[], None).await;
    assert_eq!(state.body["needed"], true);
}

#[sqlx::test]
async fn signs_in_and_out(db: PgPool) {
    let app = app(&db);
    set_up(&app).await;
    let login = |email: &str, password: &str| {
        let body = json!({ "email": email, "password": password });
        send(&app, "POST", "/api/auth/login", &[], Some(body))
    };

    let wrong = login("owner@example.com", "not-the-password").await;
    let unknown = login("nobody@example.com", PASSWORD).await;
    for answer in [wrong, unknown] {
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
        assert_eq!(answer.body["error"]["code"], "bad_credentials");
        assert!(answer.cookie.is_empty());
    }

    let answer = login(" OWNER@example.com ", PASSWORD).await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.body["is_admin"], true);
    assert_eq!(answer.body["company"]["currency"], "EGP");
    assert_eq!(answer.body["company"]["work_days"], json!([1, 2, 3, 4, 7]));
    let session = answer.cookie.split(';').next().unwrap().to_owned();
    assert_eq!(me(&app, &session).await, StatusCode::OK);

    let out = send(
        &app,
        "POST",
        "/api/auth/logout",
        &[("cookie", &session)],
        None,
    )
    .await;
    assert_eq!(out.status, StatusCode::NO_CONTENT);
    assert!(out.cookie.contains("Max-Age=0"));
    assert_eq!(me(&app, &session).await, StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn limits_sign_in_tries(db: PgPool) {
    let app = app(&db);
    set_up(&app).await;
    let right = json!({ "email": "owner@example.com", "password": PASSWORD });
    for _ in 0..11 {
        let answer = send(&app, "POST", "/api/auth/login", &[], Some(right.clone())).await;
        assert_eq!(
            answer.status,
            StatusCode::OK,
            "successful tries do not count"
        );
    }
    let body = json!({ "email": "owner@example.com", "password": "wrong-password" });
    for _ in 0..10 {
        let answer = send(&app, "POST", "/api/auth/login", &[], Some(body.clone())).await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
    }
    let answer = send(&app, "POST", "/api/auth/login", &[], Some(body)).await;
    assert_eq!(answer.status, StatusCode::TOO_MANY_REQUESTS);
}

#[sqlx::test]
async fn sessions_end_by_expiry_and_by_disabling(db: PgPool) {
    let app = app(&db);
    let session = set_up(&app).await;
    let run = |sql: &'static str| sqlx::query(sql).execute(&db);

    run("UPDATE sessions SET expires_at = now()").await.unwrap();
    assert_eq!(me(&app, &session).await, StatusCode::UNAUTHORIZED);
    run("UPDATE sessions SET expires_at = now() + interval '1 hour'")
        .await
        .unwrap();
    assert_eq!(me(&app, &session).await, StatusCode::OK);
    run("UPDATE users SET disabled_at = now()").await.unwrap();
    assert_eq!(me(&app, &session).await, StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn refuses_changes_sent_by_another_site(db: PgPool) {
    let app = app(&db);
    let session = set_up(&app).await;
    let cookie = ("cookie", session.as_str());
    let host = ("host", "crewvana.test");
    for foreign in [
        ("sec-fetch-site", "cross-site"),
        ("sec-fetch-site", "same-site"),
        ("origin", "https://evil.example"),
        ("origin", "null"),
    ] {
        let answer = send(
            &app,
            "POST",
            "/api/auth/logout",
            &[cookie, host, foreign],
            None,
        )
        .await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{foreign:?}");
    }
    assert_eq!(me(&app, &session).await, StatusCode::OK);

    let own = ("origin", "https://crewvana.test");
    let answer = send(&app, "POST", "/api/auth/logout", &[cookie, host, own], None).await;
    assert_eq!(answer.status, StatusCode::NO_CONTENT);
}

/// The token at the end of the link in the newest email to `to`.
async fn emailed_token(db: &PgPool, to: &str) -> String {
    for _ in 0..100 {
        let body: Option<String> = sqlx::query_scalar(
            "SELECT body FROM emails WHERE to_address = $1 ORDER BY id DESC LIMIT 1",
        )
        .bind(to)
        .fetch_optional(db)
        .await
        .unwrap();
        if let Some(body) = body {
            let link = body.lines().find(|line| line.starts_with("http")).unwrap();
            return link.rsplit('/').next().unwrap().to_owned();
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("no email to {to}");
}

#[sqlx::test]
async fn an_invitation_works_once_and_expires(db: PgPool) {
    let app = app(&db);
    set_up_company(&db).await;
    let hr = user(&db, "hr@example.com", false, true).await;
    let hr = session(&db, hr).await;
    let id = employee(&db, "Nour Adel", None, None).await;
    let invite = format!("/api/employees/{id}/invite");

    assert_eq!(
        ask(&app, &hr, "POST", &invite, None).await.status,
        StatusCode::CREATED
    );
    let first = emailed_token(&db, "nour.adel@example.com").await;
    assert_eq!(
        ask(&app, &hr, "POST", &invite, None).await.status,
        StatusCode::CREATED
    );
    let token = emailed_token(&db, "nour.adel@example.com").await;
    let path = |token: &str| format!("/api/auth/tokens/{token}");
    let body = || Some(json!({ "password": "a-new-password" }));

    // Only the hash is stored, and the earlier link stopped working.
    assert_eq!(count(&db, "SELECT count(*) FROM tokens").await, 1);
    let stored: Vec<u8> = sqlx::query_scalar("SELECT token_hash FROM tokens")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_ne!(stored, token.as_bytes());
    assert_eq!(
        ask(&app, "", "GET", &path(&first), None).await.status,
        StatusCode::NOT_FOUND
    );

    let fresh = path(&token);
    let (one, two) = tokio::join!(
        ask(&app, "", "POST", &fresh, body()),
        ask(&app, "", "POST", &fresh, body()),
    );
    let mut statuses = [one.status, two.status];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::NOT_FOUND]);
    assert_eq!(
        ask(&app, "", "POST", &path(&token), body()).await.body["error"]["code"],
        "link_invalid"
    );
    let again = ask(&app, &hr, "POST", &invite, None).await;
    assert_eq!(again.body["error"]["code"], "already_active");

    // A link past its time does nothing.
    let other = employee(&db, "Sami Fouad", None, None).await;
    ask(
        &app,
        &hr,
        "POST",
        &format!("/api/employees/{other}/invite"),
        None,
    )
    .await;
    let late = emailed_token(&db, "sami.fouad@example.com").await;
    sqlx::query("UPDATE tokens SET expires_at = now()")
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(
        ask(&app, "", "POST", &path(&late), body()).await.status,
        StatusCode::NOT_FOUND
    );
}

#[sqlx::test]
async fn reset_and_change_of_password_end_other_sessions(db: PgPool) {
    let app = app(&db);
    set_up_company(&db).await;
    let id = user(&db, "nour@example.com", false, false).await;
    let (old, other) = (session(&db, id).await, session(&db, id).await);

    let wrong = json!({ "current": "not-it-at-all", "password": "a-new-password" });
    let answer = ask(&app, &old, "POST", "/api/auth/password", Some(wrong)).await;
    assert!(answer.body["error"]["fields"]["current"].is_string());
    let right = json!({ "current": PASSWORD, "password": "a-new-password" });
    let answer = ask(&app, &old, "POST", "/api/auth/password", Some(right)).await;
    assert_eq!(answer.status, StatusCode::OK);
    let new = answer.cookie.split(';').next().unwrap().to_owned();
    for (session, expected) in [(&old, 401), (&other, 401), (&new, 200)] {
        assert_eq!(me(&app, session).await.as_u16(), expected);
    }

    // The same answer whether or not the address has an account.
    for email in ["nobody@example.com", "nour@example.com"] {
        let answer = ask(
            &app,
            "",
            "POST",
            "/api/auth/forgot",
            Some(json!({ "email": email })),
        )
        .await;
        assert_eq!(
            (answer.status, answer.text.len()),
            (StatusCode::NO_CONTENT, 0)
        );
    }
    let token = emailed_token(&db, "nour@example.com").await;
    assert_eq!(count(&db, "SELECT count(*) FROM emails").await, 1);
    let body = json!({ "password": "another-password" });
    let answer = ask(
        &app,
        "",
        "POST",
        &format!("/api/auth/tokens/{token}"),
        Some(body),
    )
    .await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(me(&app, &new).await, StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn one_admin_remains_when_two_demote_each_other(db: PgPool) {
    let app = app(&db);
    set_up_company(&db).await;
    for round in 0..10 {
        let a = user(&db, &format!("a{round}@example.com"), true, false).await;
        let b = user(&db, &format!("b{round}@example.com"), true, false).await;
        let (sa, sb) = (session(&db, a).await, session(&db, b).await);
        let demote = || Some(json!({ "is_admin": false, "is_hr": false, "disabled": false }));
        let (path_a, path_b) = (format!("/api/users/{a}"), format!("/api/users/{b}"));
        let own = ask(&app, &sa, "PATCH", &path_a, demote()).await;
        assert_eq!(own.body["error"]["code"], "own_account");

        let (one, two) = tokio::join!(
            ask(&app, &sa, "PATCH", &path_b, demote()),
            ask(&app, &sb, "PATCH", &path_a, demote()),
        );
        let mut statuses = [one.status, two.status];
        statuses.sort();
        assert_eq!(statuses, [StatusCode::NO_CONTENT, StatusCode::FORBIDDEN]);
        assert_eq!(
            count(&db, "SELECT count(*) FROM users WHERE is_admin").await,
            1
        );
        sqlx::query("UPDATE users SET is_admin = false")
            .execute(&db)
            .await
            .unwrap();
    }
}

#[sqlx::test]
async fn disabling_an_account_ends_its_sessions_at_once(db: PgPool) {
    let app = app(&db);
    set_up_company(&db).await;
    let admin = user(&db, "admin@example.com", true, false).await;
    let admin = session(&db, admin).await;
    let id = user(&db, "nour@example.com", false, false).await;
    let theirs = session(&db, id).await;
    let body = json!({ "is_admin": false, "is_hr": false, "disabled": true });
    let answer = ask(
        &app,
        &admin,
        "PATCH",
        &format!("/api/users/{id}"),
        Some(body),
    )
    .await;
    assert_eq!(answer.status, StatusCode::NO_CONTENT);
    assert_eq!(me(&app, &theirs).await, StatusCode::UNAUTHORIZED);
    assert_eq!(count(&db, "SELECT count(*) FROM sessions").await, 1);
}

#[sqlx::test]
async fn admins_cannot_take_over_accounts_through_links(db: PgPool) {
    set_up_company(&db).await;
    let id = employee(&db, "Nour Adel", None, None).await;
    let invite = format!("/api/employees/{id}/invite");
    let admin = user(&db, "admin@example.com", true, false).await;
    let admin = session(&db, admin).await;
    let hr = user(&db, "hr@example.com", false, true).await;
    let hr = session(&db, hr).await;

    // Without email the link is handed to the inviter, so only HR may invite.
    let app = crewvana::router(state(&db, false), "no-web-app-here");
    assert_eq!(
        ask(&app, &admin, "POST", &invite, None).await.status,
        StatusCode::FORBIDDEN
    );
    let answer = ask(&app, &hr, "POST", &invite, None).await;
    assert!(
        answer.body["link"]
            .as_str()
            .unwrap()
            .starts_with("http://crewvana.test/accept/")
    );

    // HR cannot redirect a pending account that already holds admin rights.
    sqlx::query("UPDATE users SET is_admin = true WHERE password_hash IS NULL")
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(
        ask(&app, &hr, "POST", &invite, None).await.status,
        StatusCode::FORBIDDEN
    );
}

#[sqlx::test]
async fn the_operator_can_print_a_reset_link(db: PgPool) {
    set_up_company(&db).await;
    user(&db, "owner@example.com", true, true).await;
    let gone = user(&db, "gone@example.com", false, false).await;
    sqlx::query("UPDATE users SET disabled_at = now() WHERE id = $1")
        .bind(gone)
        .execute(&db)
        .await
        .unwrap();
    let server = state(&db, false);
    for email in ["gone@example.com", "nobody@example.com", ""] {
        assert!(auth::reset_link(&server, email).await.is_err(), "{email}");
    }
    let link = auth::reset_link(&server, " Owner@Example.com ")
        .await
        .unwrap();
    let token = link
        .strip_prefix("http://crewvana.test/reset/")
        .expect("a reset link");
    let new = NewPassword {
        password: "another-long-password".into(),
    };
    auth::use_link(&db, token, new).await.unwrap();
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM tokens WHERE expires_at > now() + interval '1 hour'"
        )
        .await,
        0
    );
}

#[sqlx::test]
async fn what_cannot_be_read_or_stored_is_a_bad_request(db: PgPool) {
    set_up_company(&db).await;
    let app = app(&db);
    let null = json!({ "email": "a\u{0}@example.com", "password": PASSWORD });
    let got = send(&app, "POST", "/api/auth/login", &[], Some(null)).await;
    assert_eq!(got.status, StatusCode::BAD_REQUEST, "{}", got.text);

    let deep = axum::http::Request::post("/api/auth/login")
        .header("content-type", "application/json")
        .body(axum::body::Body::from("[".repeat(200_000)))
        .unwrap();
    let got = tower::ServiceExt::oneshot(app, deep).await.unwrap();
    assert_eq!(got.status(), StatusCode::BAD_REQUEST);
}
