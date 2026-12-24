mod common;

use axum::http::StatusCode;
use common::*;
use crewvana::{
    model::Locale,
    service::{Error, i18n},
};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

const SET_MANAGER: &str = "UPDATE employees SET manager_id = $2 WHERE id = $1";

fn assert_cycle(result: Result<sqlx::postgres::PgQueryResult, sqlx::Error>) {
    let error = Error::from(result.expect_err("a cycle was let in"));
    assert!(
        matches!(error, Error::Conflict("reporting_cycle")),
        "{error:?}"
    );
}

/// No endpoint changes a manager until job changes, so the database is asked directly.
#[sqlx::test]
async fn the_reporting_line_has_no_cycles(db: PgPool) {
    let top = employee(&db, "Top", None, None).await;
    let middle = employee(&db, "Middle", None, Some(top)).await;
    let bottom = employee(&db, "Bottom", None, Some(middle)).await;
    let set = |employee: Uuid, manager: Uuid| {
        sqlx::query(SET_MANAGER)
            .bind(employee)
            .bind(manager)
            .execute(&db)
    };
    assert_cycle(set(top, top).await);
    assert_cycle(set(top, middle).await);
    assert_cycle(set(top, bottom).await);
    for locale in [Locale::En, Locale::Ar] {
        assert_ne!(i18n::t(locale, "reporting_cycle"), "reporting_cycle");
    }

    // Two changes at once, each fine on its own.
    let (one, two) = (
        employee(&db, "One", None, None).await,
        employee(&db, "Two", None, None).await,
    );
    let mut first = db.begin().await.unwrap();
    sqlx::query(SET_MANAGER)
        .bind(one)
        .bind(two)
        .execute(&mut *first)
        .await
        .unwrap();
    let (second, ()) = tokio::join!(set(two, one), async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        first.commit().await.unwrap();
    });
    assert_cycle(second);
}

#[sqlx::test]
async fn departments_and_positions_in_use_stay_and_the_chart_keeps_to_who_is_here(db: PgPool) {
    let app = app(&db);
    set_up_company(&db).await;
    let hr = user(&db, "hr@example.com", false, true).await;
    let hr = session(&db, hr).await;
    let boss = employee(&db, "Mona Boss", None, None).await;

    let mut ids = Vec::new();
    for path in ["/api/departments", "/api/positions"] {
        let body = json!({ "name": " Design ", "name_ar": "التصميم" });
        let made = ask(&app, &hr, "POST", path, Some(body)).await;
        assert_eq!(made.status, StatusCode::CREATED, "{}", made.text);
        ids.push(made.body["id"].as_str().unwrap().to_owned());
        let again = ask(&app, &hr, "POST", path, Some(json!({ "name": "design" }))).await;
        assert!(
            again.body["error"]["fields"]["name"].is_string(),
            "{}",
            again.text
        );
    }

    let new = |department: &str| {
        json!({
            "full_name": "Nour Adel", "work_email": "nour@example.com", "hire_date": "2026-01-05",
            "department_id": department, "position_id": ids[1], "manager_id": boss
        })
    };
    let nowhere = new(&Uuid::nil().to_string());
    let refused = ask(&app, &hr, "POST", "/api/employees", Some(nowhere)).await;
    assert!(
        refused.body["error"]["fields"]["department_id"].is_string(),
        "{}",
        refused.text
    );
    let made = ask(&app, &hr, "POST", "/api/employees", Some(new(&ids[0]))).await;
    assert_eq!(made.status, StatusCode::CREATED, "{}", made.text);
    assert_eq!(made.body["department"], "Design");
    assert_eq!(made.body["position_ar"], "التصميم");
    assert_eq!(made.body["manager"], "Mona Boss");

    for (path, id, code) in [
        ("/api/departments", &ids[0], "department_in_use"),
        ("/api/positions", &ids[1], "position_in_use"),
    ] {
        let refused = ask(&app, &hr, "DELETE", &format!("{path}/{id}"), None).await;
        assert_eq!(refused.status, StatusCode::CONFLICT, "{}", refused.text);
        assert_eq!(refused.body["error"]["code"], code);
    }

    // The manager leaves: gone from the chart, and their report has no manager there.
    sqlx::query("UPDATE employees SET last_day = '2026-01-31' WHERE id = $1")
        .bind(boss)
        .execute(&db)
        .await
        .unwrap();
    let chart = ask(&app, &hr, "GET", "/api/org", None).await.body;
    assert_eq!(chart.as_array().unwrap().len(), 1, "{chart}");
    assert_eq!(chart[0]["full_name"], "Nour Adel");
    assert_eq!(chart[0]["manager_id"], json!(null));
}
