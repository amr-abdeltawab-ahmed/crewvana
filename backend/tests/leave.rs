mod common;

use axum::{Router, http::StatusCode};
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

async fn number(db: &PgPool, sql: &'static str) -> i32 {
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

/// The company, HR's session, one person hired at the start of last year, and this year.
async fn world(db: &PgPool) -> (Router, String, Uuid, i32) {
    set_up_company(db).await;
    let year = number(
        db,
        "SELECT extract(year FROM now() AT TIME ZONE 'Africa/Cairo')::int",
    )
    .await;
    sqlx::query("UPDATE company SET first_leave_year = $1")
        .bind(year - 1)
        .execute(db)
        .await
        .unwrap();
    let hr = user(db, "hr@example.com", false, true).await;
    let person = employee(db, "Nour Subject", None, None).await;
    sqlx::query("UPDATE employees SET hire_date = make_date($1, 1, 1)")
        .bind(year - 1)
        .execute(db)
        .await
        .unwrap();
    (app(db), session(db, hr).await, person, year)
}

async fn kind(app: &Router, hr: &str, name: &str, confidential: bool) -> String {
    let body = json!({
        "name": name, "paid": true, "tracks_balance": true, "confidential": confidential,
        "annual_half_days": 42, "accrual": "upfront", "carry_cap_half_days": 10
    });
    let made = ask(app, hr, "POST", "/api/leave-types", Some(body)).await;
    assert_eq!(made.status, StatusCode::CREATED, "{}", made.text);
    made.body["id"].as_str().unwrap().to_owned()
}

#[sqlx::test]
async fn adjustments_at_once_and_what_carries_over(db: PgPool) {
    let (app, hr, person, year) = world(&db).await;
    let kind = kind(&app, &hr, "Annual", false).await;
    let path = format!("/api/employees/{person}/balances");
    let adjust = format!("{path}/adjust");
    let by = |year: i32, half_days: i32| {
        Some(
            json!({ "leave_type_id": kind, "year": year, "half_days": half_days, "reason": "why" }),
        )
    };
    let balance = async |year: i32| -> Value {
        let answer = ask(&app, &hr, "GET", &format!("{path}?year={year}"), None).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
        answer.body[0].clone()
    };

    // Two readers open the same years at once.
    let (one, two) = tokio::join!(balance(year), balance(year));
    assert_eq!(one, two);
    assert_eq!((&one["carried"], &one["lapses"]), (&json!(10), &json!(42)));
    assert_eq!(count(&db, "SELECT count(*) FROM leave_balances").await, 2);

    // Both count, and the next year follows.
    let (a, b) = tokio::join!(
        ask(&app, &hr, "POST", &adjust, by(year - 1, -18)),
        ask(&app, &hr, "POST", &adjust, by(year - 1, -18)),
    );
    assert_eq!(
        (a.status, b.status),
        (StatusCode::NO_CONTENT, StatusCode::NO_CONTENT),
        "{} {}",
        a.text,
        b.text
    );
    assert_eq!(balance(year - 1).await["adjusted"], -36);
    assert_eq!(balance(year).await["carried"], 6);

    // Each fits alone, not both.
    let (a, b) = tokio::join!(
        ask(&app, &hr, "POST", &adjust, by(year, -30)),
        ask(&app, &hr, "POST", &adjust, by(year, -30)),
    );
    let mut statuses = [a.status, b.status];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::NO_CONTENT, StatusCode::CONFLICT]);
    assert_eq!(balance(year).await["adjusted"], -30);

    // A change to last year that would overdraw this one is refused whole.
    sqlx::query("UPDATE leave_balances SET taken = 18 WHERE year = $1")
        .bind(year)
        .execute(&db)
        .await
        .unwrap();
    let refused = ask(&app, &hr, "POST", &adjust, by(year - 1, -2)).await;
    assert_eq!(
        refused.body["error"]["code"], "balance_too_low",
        "{}",
        refused.text
    );
    assert_eq!(balance(year - 1).await["adjusted"], -36);
    assert_eq!(
        count(&db, "SELECT count(*) FROM leave_adjustments").await,
        3
    );
}

#[sqlx::test]
async fn a_holiday_under_leave_gives_days_back(db: PgPool) {
    let (app, hr, person, _) = world(&db).await;
    let kind = kind(&app, &hr, "Annual", false).await;
    // A Monday at least two weeks ahead, with its Tuesday and Wednesday in the same year.
    let monday =
        "(SELECT CASE WHEN extract(year FROM m) = extract(year FROM m + 2) THEN m ELSE m + 7 END
                   FROM (SELECT date_trunc('week', current_date + 14)::date AS m) w)";
    let tuesday: String =
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT ({monday} + 1)::text")))
            .fetch_one(&db)
            .await
            .unwrap();
    for sql in [
        format!(
            "INSERT INTO leave_balances (employee_id, leave_type_id, year, annual, monthly, carry_cap, entitled, carried, taken)
             VALUES ('{person}', '{kind}', extract(year FROM {monday}), 42, false, 10, 42, 0, 6)"
        ),
        format!(
            "INSERT INTO leave_requests (employee_id, leave_type_id, start_date, end_date, starts_midday, ends_midday,
                                         half_days, work_days, status, created_by, decided_at)
             VALUES ('{person}', '{kind}', {monday}, {monday} + 2, false, false, 6, '{{1,2,3,4,7}}', 'approved', '{person}', now())"
        ),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(sql)).execute(&db).await.unwrap();
    }
    let days = async || {
        (
            number(&db, "SELECT half_days FROM leave_requests").await,
            number(&db, "SELECT taken FROM leave_balances").await,
        )
    };
    let holiday = Some(json!({ "day": tuesday, "name": "Day off" }));
    let one = format!("/api/holidays/{tuesday}");

    let added = ask(&app, &hr, "POST", "/api/holidays", holiday.clone()).await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);
    assert_eq!(days().await, (4, 4));
    let gone = ask(&app, &hr, "DELETE", &one, None).await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT, "{}", gone.text);
    assert_eq!(days().await, (6, 6));

    ask(&app, &hr, "POST", "/api/holidays", holiday).await;
    sqlx::query("UPDATE leave_balances SET entitled = 4")
        .execute(&db)
        .await
        .unwrap();
    let refused = ask(&app, &hr, "DELETE", &one, None).await;
    assert_eq!(
        refused.body["error"]["code"], "leave_overdrawn",
        "{}",
        refused.text
    );
    assert!(refused.text.contains("Nour Subject"), "{}", refused.text);
    assert_eq!(days().await, (4, 4));
    assert_eq!(count(&db, "SELECT count(*) FROM holidays").await, 1);
}

#[sqlx::test]
async fn a_manager_does_not_see_confidential_balances(db: PgPool) {
    let (app, hr, person, _) = world(&db).await;
    kind(&app, &hr, "Annual", false).await;
    kind(&app, &hr, "Private kind", true).await;
    let boss = user(&db, "boss@example.com", false, false).await;
    let manager = employee(&db, "Mona Boss", Some(boss), None).await;
    sqlx::query("UPDATE employees SET manager_id = $1 WHERE id = $2")
        .bind(manager)
        .bind(person)
        .execute(&db)
        .await
        .unwrap();
    let path = format!("/api/employees/{person}/balances");
    let seen = ask(&app, &session(&db, boss).await, "GET", &path, None).await;
    assert_eq!(seen.body.as_array().map(Vec::len), Some(1), "{}", seen.text);
    assert!(!seen.text.contains("Private kind"));
    let all = ask(&app, &hr, "GET", &path, None).await;
    assert_eq!(all.body.as_array().map(Vec::len), Some(2), "{}", all.text);
}

#[sqlx::test]
async fn a_corrected_hire_date_changes_what_existing_years_give(db: PgPool) {
    let (app, hr, person, year) = world(&db).await;
    let kind = kind(&app, &hr, "Annual", false).await;
    let balances = format!("/api/employees/{person}/balances");
    ask(&app, &hr, "GET", &balances, None).await;
    // The type changes afterwards: the rows keep the policy they were made with.
    sqlx::query("UPDATE leave_types SET annual_half_days = 100 WHERE id = $1::uuid")
        .bind(&kind)
        .execute(&db)
        .await
        .unwrap();
    let hired = async |day: String| {
        let body = json!({
            "full_name": "Nour Subject", "work_email": "nour.subject@example.com", "hire_date": day
        });
        let path = format!("/api/employees/{person}");
        ask(&app, &hr, "PATCH", &path, Some(body)).await
    };
    let rows =
        "SELECT string_agg(entitled || '+' || carried, ' ' ORDER BY year) FROM leave_balances";
    let now = async || -> String { sqlx::query_scalar(rows).fetch_one(&db).await.unwrap() };
    assert_eq!(now().await, "42+0 42+10");

    // Half of last year: 21 half days, of which 10 carry over.
    let moved = hired(format!("{}-07-01", year - 1)).await;
    assert_eq!(moved.status, StatusCode::OK, "{}", moved.text);
    assert_eq!(now().await, "21+0 42+10");

    // Hired this year, with days already taken from last year: refused whole.
    sqlx::query("UPDATE leave_balances SET taken = 2 WHERE year = $1")
        .bind(year - 1)
        .execute(&db)
        .await
        .unwrap();
    let refused = hired(format!("{year}-01-01")).await;
    assert_eq!(
        refused.body["error"]["code"], "balance_too_low",
        "{}",
        refused.text
    );
    assert_eq!(now().await, "21+0 42+10");
    let kept = "SELECT extract(month FROM hire_date)::int FROM employees";
    assert_eq!(number(&db, kept).await, 7);
}
