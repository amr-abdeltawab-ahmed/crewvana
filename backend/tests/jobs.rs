mod common;

use axum::{Router, http::StatusCode};
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;

/// An employee added through the API, so that their history starts.
async fn hire(app: &Router, hr: &str, name: &str) -> String {
    let new = json!({
        "full_name": name, "work_email": format!("{name}@example.com"), "hire_date": "2026-01-05"
    });
    let made = ask(app, hr, "POST", "/api/employees", Some(new)).await;
    assert_eq!(made.status, StatusCode::CREATED, "{}", made.text);
    made.body["id"].as_str().unwrap().to_owned()
}

/// The history, after checking that the record says what its first row says.
async fn history(app: &Router, hr: &str, id: &str) -> Vec<Value> {
    let record = ask(app, hr, "GET", &format!("/api/employees/{id}"), None).await;
    let path = format!("/api/employees/{id}/job-changes");
    let rows = ask(app, hr, "GET", &path, None).await.body;
    let rows = rows.as_array().unwrap().clone();
    for field in ["department_id", "position_id", "manager_id"] {
        assert_eq!(record.body[field], rows[0][field], "{field} of {rows:?}");
    }
    rows
}

#[sqlx::test]
async fn the_record_follows_the_newest_change(db: PgPool) {
    let app = app(&db);
    set_up_company(&db).await;
    let hr = user(&db, "hr@example.com", false, true).await;
    let hr = session(&db, hr).await;
    let (nour, mona, omar) = (
        hire(&app, &hr, "nour").await,
        hire(&app, &hr, "mona").await,
        hire(&app, &hr, "omar").await,
    );
    let path = format!("/api/employees/{nour}/job-changes");
    let change = |day: &str, manager: &str| {
        Some(json!({ "effective_on": day, "manager_id": manager, "note": " a note " }))
    };
    assert_eq!(
        history(&app, &hr, &nour).await[0]["effective_on"],
        "2026-01-05"
    );

    for day in ["2026-01-04", "2100-01-01", "soon"] {
        let refused = ask(&app, &hr, "POST", &path, change(day, &mona)).await;
        assert!(
            refused.body["error"]["fields"]["effective_on"].is_string(),
            "{day}: {}",
            refused.text
        );
    }
    let nobody = change("2026-03-01", "00000000-0000-0000-0000-000000000000");
    let refused = ask(&app, &hr, "POST", &path, nobody).await;
    assert!(
        refused.body["error"]["fields"]["manager_id"].is_string(),
        "{}",
        refused.text
    );

    // A later change, then one dated before it: the second only fills in the history.
    for (day, manager) in [("2026-06-01", &mona), ("2026-03-01", &omar)] {
        let done = ask(&app, &hr, "POST", &path, change(day, manager)).await;
        assert_eq!(done.status, StatusCode::NO_CONTENT, "{}", done.text);
    }
    let rows = history(&app, &hr, &nour).await;
    let days: Vec<_> = rows.iter().map(|row| row["effective_on"].clone()).collect();
    assert_eq!(days, ["2026-06-01", "2026-03-01", "2026-01-05"]);
    assert_eq!(rows[0]["manager_id"], mona.as_str());
    assert_eq!(rows[0]["note"], "a note");

    let (one, two) = tokio::join!(
        ask(&app, &hr, "POST", &path, change("2026-07-01", &mona)),
        ask(&app, &hr, "POST", &path, change("2026-08-01", &omar)),
    );
    assert_eq!(
        (one.status, two.status),
        (StatusCode::NO_CONTENT, StatusCode::NO_CONTENT)
    );
    assert_eq!(
        history(&app, &hr, &nour).await[0]["manager_id"],
        omar.as_str()
    );

    // The history is kept, and so is what it names.
    assert!(
        sqlx::query("DELETE FROM job_changes")
            .execute(&db)
            .await
            .is_err()
    );
    let unit = ask(
        &app,
        &hr,
        "POST",
        "/api/departments",
        Some(json!({ "name": "Design" })),
    )
    .await;
    let department = unit.body["id"].clone();
    for (day, department) in [
        ("2026-02-01", department.clone()),
        ("2026-09-01", Value::Null),
    ] {
        let body = json!({ "effective_on": day, "department_id": department });
        ask(&app, &hr, "POST", &path, Some(body)).await;
    }
    let delete = format!("/api/departments/{}", department.as_str().unwrap());
    let refused = ask(&app, &hr, "DELETE", &delete, None).await;
    assert_eq!(
        refused.body["error"]["code"], "department_in_use",
        "{}",
        refused.text
    );

    sqlx::query("UPDATE employees SET last_day = '2026-10-01' WHERE full_name = 'mona'")
        .execute(&db)
        .await
        .unwrap();
    let refused = ask(&app, &hr, "POST", &path, change("2026-11-01", &mona)).await;
    assert!(
        refused.body["error"]["fields"]["manager_id"].is_string(),
        "{}",
        refused.text
    );
}

#[sqlx::test]
async fn job_changes_cannot_close_a_circle(db: PgPool) {
    let app = app(&db);
    set_up_company(&db).await;
    let hr = user(&db, "hr@example.com", false, true).await;
    let hr = session(&db, hr).await;
    let change =
        |manager: &str| Some(json!({ "effective_on": "2026-06-01", "manager_id": manager }));
    let path = |id: &str| format!("/api/employees/{id}/job-changes");

    // Two changes at once, each fine on its own; several times, as the timing varies.
    for round in 0..5 {
        let one = hire(&app, &hr, &format!("one{round}")).await;
        let two = hire(&app, &hr, &format!("two{round}")).await;
        let (first, second) = (path(&one), path(&two));
        let (a, b) = tokio::join!(
            ask(&app, &hr, "POST", &first, change(&two)),
            ask(&app, &hr, "POST", &second, change(&one)),
        );
        let mut statuses = [a.status, b.status];
        statuses.sort();
        assert_eq!(
            statuses,
            [StatusCode::NO_CONTENT, StatusCode::CONFLICT],
            "{} {}",
            a.text,
            b.text
        );
        let refused = if a.status == StatusCode::CONFLICT {
            a
        } else {
            b
        };
        assert_eq!(refused.body["error"]["code"], "reporting_cycle");

        // The refused one left no row behind.
        let rows = history(&app, &hr, &one).await.len() + history(&app, &hr, &two).await.len();
        assert_eq!(rows, 3);
        let own = ask(&app, &hr, "POST", &first, change(&one)).await;
        assert_eq!(own.body["error"]["code"], "reporting_cycle", "{}", own.text);
    }
}
