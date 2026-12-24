mod common;

use std::time::Duration;

use axum::{Router, http::StatusCode};
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

/// The company with a Monday to Friday week, and HR's session.
async fn world(db: &PgPool) -> (Router, String) {
    set_up_company(db).await;
    sqlx::query("UPDATE company SET work_days = '{1,2,3,4,5}'")
        .execute(db)
        .await
        .unwrap();
    let hr = user(db, "hr@example.com", false, true).await;
    (app(db), session(db, hr).await)
}

async fn ok(app: &Router, hr: &str, method: &str, path: &str, body: Option<Value>) -> Value {
    let answer = ask(app, hr, method, path, body).await;
    assert!(
        answer.status.is_success(),
        "{method} {path}: {}",
        answer.text
    );
    answer.body
}

async fn hired(db: &PgPool, name: &str, from: &str, to: Option<&str>) -> Uuid {
    let id = employee(db, name, None, None).await;
    sqlx::query("UPDATE employees SET hire_date = $2::date, last_day = $3::date WHERE id = $1")
        .bind(id)
        .bind(from)
        .bind(to)
        .execute(db)
        .await
        .unwrap();
    id
}

/// An open-ended contract unless `until` (the day after the last) is given.
async fn contract(db: &PgPool, person: Uuid, from: &str, until: Option<&str>, salary: i64) {
    sqlx::query(
        "INSERT INTO contracts (employee_id, kind, during, monthly_salary_minor)
         VALUES ($1, 'permanent', daterange($2::date, $3::date), $4)",
    )
    .bind(person)
    .bind(from)
    .bind(until)
    .bind(salary)
    .execute(db)
    .await
    .unwrap();
}

async fn unpaid_type(db: &PgPool) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO leave_types (name, paid, tracks_balance, confidential, annual_half_days, accrual, carry_cap_half_days)
         VALUES ('Unpaid', false, false, false, 0, 'upfront', 0) RETURNING id",
    )
    .fetch_one(db)
    .await
    .unwrap()
}

/// One whole day of unpaid leave.
async fn leave(db: &PgPool, person: Uuid, kind: Uuid, day: &str, status: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO leave_requests (employee_id, leave_type_id, start_date, end_date, starts_midday,
             ends_midday, half_days, work_days, status, created_by, decided_at)
         VALUES ($1, $2, $3::date, $3::date, false, false, 2, '{1,2,3,4,5}', $4, $1,
             CASE WHEN $4 = 'approved' THEN now() END) RETURNING id",
    )
    .bind(person)
    .bind(kind)
    .bind(day)
    .bind(status)
    .fetch_one(db)
    .await
    .unwrap()
}

async fn start(app: &Router, hr: &str, period: &str) -> Value {
    let body = json!({ "period": period });
    ok(app, hr, "POST", "/api/payroll-runs", Some(body)).await
}

fn run_path(run: &Value) -> String {
    format!("/api/payroll-runs/{}", run["id"].as_str().unwrap())
}

fn slip(run: &Value, person: Uuid) -> &Value {
    let items = run["items"].as_array().unwrap();
    let id = person.to_string();
    items
        .iter()
        .find(|p| p["employee_id"] == id.as_str())
        .unwrap()
}

async fn owed(db: &PgPool) -> Vec<i64> {
    sqlx::query_scalar(
        "SELECT amount_minor FROM pay_adjustments WHERE source = 'correction' AND run_id IS NULL",
    )
    .fetch_all(db)
    .await
    .unwrap()
}

#[sqlx::test]
async fn worked_example_end_to_end_and_frozen(db: PgPool) {
    let (app, hr) = world(&db).await;
    let person = hired(&db, "Nour Subject", "2027-03-15", None).await;
    let terms =
        json!({ "kind": "permanent", "start": "2027-03-15", "end": null, "salary_minor": 460000 });
    let contracts = format!("/api/employees/{person}/contracts");
    ok(&app, &hr, "POST", &contracts, Some(terms)).await;
    let transport = json!({ "name": "Transport", "kind": "earning", "amount_minor": 10000 });
    let transport = ok(&app, &hr, "POST", "/api/pay-components", Some(transport)).await;
    let assigned = json!({ "component_ids": [transport["id"]] });
    let path = format!("/api/employees/{person}/components");
    ok(&app, &hr, "PUT", &path, Some(assigned)).await;
    for (position, name, cap, brackets) in [
        (
            1,
            "Insurance",
            Some(500000),
            json!([{ "over_minor": 0, "rate_bp": 800 }]),
        ),
        (
            2,
            "Income tax",
            None,
            json!([{ "over_minor": 0, "rate_bp": 0 }, { "over_minor": 100000, "rate_bp": 1000 },
                   { "over_minor": 300000, "rate_bp": 2000 }]),
        ),
    ] {
        let rule = json!({ "name": name, "cap_minor": cap, "brackets": brackets,
                           "position": position, "enabled": true });
        ok(&app, &hr, "POST", "/api/pay-rules", Some(rule)).await;
    }
    let kind = unpaid_type(&db).await;
    leave(&db, person, kind, "2027-03-22", "approved").await;

    let run = start(&app, &hr, "2027-03").await;
    let made = slip(&run, person);
    let figures = [
        "period_half_days",
        "paid_half_days",
        "unpaid_half_days",
        "base_minor",
        "gross_minor",
        "deductions_minor",
        "net_minor",
    ]
    .map(|key| made[key].as_i64().unwrap());
    assert_eq!(figures, [46, 24, 2, 240000, 245217, 34139, 211078]);
    ok(
        &app,
        &hr,
        "POST",
        &format!("{}/finalize", run_path(&run)),
        None,
    )
    .await;
    let frozen = ok(&app, &hr, "GET", &run_path(&run), None).await;

    for sql in [
        "UPDATE payslips SET employee_name = 'x'",
        "DELETE FROM payslip_lines",
        "DELETE FROM payroll_runs",
    ] {
        assert!(sqlx::query(sql).execute(&db).await.is_err(), "{sql}");
    }
    // A salary change afterwards leaves the payslip alone and owes a correction.
    let id: Uuid = sqlx::query_scalar("SELECT id FROM contracts")
        .fetch_one(&db)
        .await
        .unwrap();
    let raise =
        json!({ "kind": "permanent", "start": "2027-03-15", "end": null, "salary_minor": 506000 });
    ok(
        &app,
        &hr,
        "PATCH",
        &format!("/api/contracts/{id}"),
        Some(raise.clone()),
    )
    .await;
    assert_eq!(ok(&app, &hr, "GET", &run_path(&run), None).await, frozen);
    assert_eq!(owed(&db).await, [24000]);
    ok(
        &app,
        &hr,
        "PATCH",
        &format!("/api/contracts/{id}"),
        Some(raise),
    )
    .await;
    assert_eq!(owed(&db).await, [24000]);
}

#[sqlx::test]
async fn joiner_leaver_and_salary_change_inside_a_month(db: PgPool) {
    let (app, hr) = world(&db).await;
    sqlx::query("UPDATE company SET work_days = '{1,2,3,4,7}'")
        .execute(&db)
        .await
        .unwrap();
    let joiner = hired(&db, "Joiner", "2026-03-15", None).await;
    let leaver = hired(&db, "Leaver", "2026-01-05", Some("2026-03-12")).await;
    let changed = hired(&db, "Changed", "2026-01-05", None).await;
    contract(&db, joiner, "2026-03-15", None, 460000).await;
    contract(&db, leaver, "2026-01-05", None, 460000).await;

    let body = Some(json!({ "period": "2026-03" }));
    let refused = ask(&app, &hr, "POST", "/api/payroll-runs", body).await;
    assert_eq!(
        refused.body["error"]["code"], "no_contract",
        "{}",
        refused.text
    );
    assert!(refused.text.contains("Changed"), "{}", refused.text);

    contract(&db, changed, "2026-01-05", Some("2026-03-13"), 100001).await;
    contract(&db, changed, "2026-03-13", None, 200001).await;
    let run = start(&app, &hr, "2026-03").await;
    for (person, base) in [(joiner, 260000), (leaver, 200000), (changed, 156523)] {
        assert_eq!(slip(&run, person)["base_minor"], base);
    }

    // What changed between draft and finalize is noticed.
    sqlx::query("UPDATE contracts SET monthly_salary_minor = 1 WHERE employee_id = $1")
        .bind(leaver)
        .execute(&db)
        .await
        .unwrap();
    let finalize = format!("{}/finalize", run_path(&run));
    let stale = ask(&app, &hr, "POST", &finalize, None).await;
    assert_eq!(
        stale.body["error"]["code"], "draft_outdated",
        "{}",
        stale.text
    );
    ok(
        &app,
        &hr,
        "POST",
        &format!("{}/recalculate", run_path(&run)),
        None,
    )
    .await;
    ok(&app, &hr, "POST", &finalize, None).await;
}

#[sqlx::test]
async fn unpaid_leave_and_its_cancellation_after_the_month_was_paid(db: PgPool) {
    let (app, hr) = world(&db).await;
    let (before, now, first, second): (String, String, String, String) = sqlx::query_as(
        "SELECT to_char(m - interval '1 month', 'YYYY-MM'), to_char(m, 'YYYY-MM'),
                monday::text, (monday + 1)::text
         FROM (SELECT date_trunc('month', now() AT TIME ZONE 'Africa/Cairo') AS m) a,
              LATERAL (SELECT date_trunc('week', (m - interval '1 month')::date + 6)::date AS monday) b",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    let person = hired(&db, "Nour Subject", "2025-01-06", None).await;
    contract(&db, person, "2025-01-06", None, 460000).await;
    let kind = unpaid_type(&db).await;
    let one = leave(&db, person, kind, &first, "pending").await;

    let run = start(&app, &hr, &before).await;
    let period = slip(&run, person)["period_half_days"].as_i64().unwrap();
    ok(
        &app,
        &hr,
        "POST",
        &format!("{}/finalize", run_path(&run)),
        None,
    )
    .await;
    // One day of the month, rounded as the base is.
    let day = 460000 - (2 * 460000 * (period - 2) + period) / (2 * period);

    let approve = format!("/api/leave-requests/{one}/approve");
    ok(&app, &hr, "POST", &approve, Some(json!({}))).await;
    assert_eq!(owed(&db).await, [-day]);
    ok(
        &app,
        &hr,
        "POST",
        &format!("/api/leave-requests/{one}/cancel"),
        None,
    )
    .await;
    assert!(owed(&db).await.is_empty());

    let two = leave(&db, person, kind, &second, "pending").await;
    let approve = format!("/api/leave-requests/{two}/approve");
    ok(&app, &hr, "POST", &approve, Some(json!({}))).await;
    let next = start(&app, &hr, &now).await;
    assert_eq!(slip(&next, person)["gross_minor"], 460000 - day);
    ok(
        &app,
        &hr,
        "POST",
        &format!("{}/finalize", run_path(&next)),
        None,
    )
    .await;
    assert!(owed(&db).await.is_empty());
    // Cancelled after the deduction was paid: it comes back.
    ok(
        &app,
        &hr,
        "POST",
        &format!("/api/leave-requests/{two}/cancel"),
        None,
    )
    .await;
    assert_eq!(owed(&db).await, [day]);
}

#[sqlx::test]
async fn runs_and_finalizations_at_once(db: PgPool) {
    let (app, hr) = world(&db).await;
    let person = hired(&db, "Nour Subject", "2026-01-05", None).await;
    contract(&db, person, "2026-01-05", None, 460000).await;
    let create = |period: &str| {
        let body = Some(json!({ "period": period }));
        ask(&app, &hr, "POST", "/api/payroll-runs", body)
    };
    // The same month, then two months: one draft either way.
    for (one, two) in [("2026-02", "2026-02"), ("2026-03", "2026-04")] {
        let (a, b) = tokio::join!(create(one), create(two));
        let mut statuses = [a.status, b.status];
        statuses.sort();
        assert_eq!(
            statuses,
            [StatusCode::CREATED, StatusCode::CONFLICT],
            "{} {}",
            a.text,
            b.text
        );
        assert_eq!(
            count(
                &db,
                "SELECT count(*) FROM payroll_runs WHERE status = 'draft'"
            )
            .await,
            1
        );
        let made = if a.status == StatusCode::CREATED {
            a.body
        } else {
            b.body
        };
        let finalize = format!("{}/finalize", run_path(&made));
        let (a, b) = tokio::join!(
            ask(&app, &hr, "POST", &finalize, None),
            ask(&app, &hr, "POST", &finalize, None),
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
    }
}

/// A request in the background, to see whether it waits.
fn later(
    app: &Router,
    hr: &str,
    method: &'static str,
    path: String,
    body: Option<Value>,
) -> tokio::task::JoinHandle<(StatusCode, String)> {
    let (app, hr) = (app.clone(), hr.to_owned());
    tokio::spawn(async move {
        let answer = ask(&app, &hr, method, &path, body).await;
        (answer.status, answer.text)
    })
}

const AWHILE: Duration = Duration::from_millis(500);

#[sqlx::test]
async fn finalizing_and_writing_wait_for_each_other(db: PgPool) {
    let (app, hr) = world(&db).await;
    let person = hired(&db, "Nour Subject", "2026-01-05", None).await;
    contract(&db, person, "2026-01-05", Some("2027-01-01"), 460000).await;
    let kind = unpaid_type(&db).await;
    let run = start(&app, &hr, "2026-03").await;

    // A leave approval in progress: finalizing waits for it, and then sees it.
    let mut tx = db.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM company FOR SHARE")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO leave_requests (employee_id, leave_type_id, start_date, end_date, starts_midday,
             ends_midday, half_days, work_days, status, created_by, decided_at)
         VALUES ($1, $2, '2026-03-02', '2026-03-02', false, false, 2, '{1,2,3,4,5}', 'approved', $1, now())",
    )
    .bind(person)
    .bind(kind)
    .execute(&mut *tx)
    .await
    .unwrap();
    let finalize = later(
        &app,
        &hr,
        "POST",
        format!("{}/finalize", run_path(&run)),
        None,
    );
    tokio::time::sleep(AWHILE).await;
    assert!(!finalize.is_finished());
    tx.commit().await.unwrap();
    let (status, text) = finalize.await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{text}");
    assert!(text.contains("draft_outdated"), "{text}");

    // A finalization in progress: every write it is calculated from waits.
    let mut tx = db.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM company FOR UPDATE")
        .execute(&mut *tx)
        .await
        .unwrap();
    let terms =
        json!({ "kind": "permanent", "start": "2027-01-01", "end": null, "salary_minor": 1 });
    let adjustment = json!({ "employee_id": person, "amount_minor": 5, "reason": "bonus" });
    let writes = [
        later(
            &app,
            &hr,
            "POST",
            format!("/api/employees/{person}/contracts"),
            Some(terms),
        ),
        later(
            &app,
            &hr,
            "POST",
            "/api/pay-adjustments".into(),
            Some(adjustment),
        ),
        later(
            &app,
            &hr,
            "PUT",
            format!("/api/employees/{person}/components"),
            Some(json!({ "component_ids": [] })),
        ),
    ];
    tokio::time::sleep(AWHILE).await;
    assert!(writes.iter().all(|write| !write.is_finished()));
    tx.commit().await.unwrap();
    for write in writes {
        let (status, text) = write.await.unwrap();
        assert!(status.is_success(), "{text}");
    }
}

#[sqlx::test]
async fn a_payslip_pdf_is_the_same_each_time_and_csv_escapes_formulas(db: PgPool) {
    let (app, hr) = world(&db).await;
    let person = hired(&db, "=Nour", "2026-01-05", None).await;
    contract(&db, person, "2026-01-05", None, 460000).await;
    let run = start(&app, &hr, "2026-03").await;
    let pdf = format!(
        "/api/payslips/{}/pdf",
        slip(&run, person)["id"].as_str().unwrap()
    );
    for language in ["en", "ar"] {
        let headers = [("cookie", hr.as_str()), ("accept-language", language)];
        let one = send(&app, "GET", &pdf, &headers, None).await;
        let two = send(&app, "GET", &pdf, &headers, None).await;
        assert!(one.text.starts_with("%PDF"), "{}", one.text);
        assert_eq!(one.text, two.text);
    }
    let file = ask(
        &app,
        &hr,
        "GET",
        &format!("{}/export.csv", run_path(&run)),
        None,
    )
    .await;
    assert!(file.text.contains("2026-03,'=Nour,"), "{}", file.text);
    assert!(file.text.contains("4600.00"), "{}", file.text);
}

#[sqlx::test]
async fn a_holiday_on_a_paid_unpaid_day_gives_it_back(db: PgPool) {
    let (app, hr) = world(&db).await;
    let person = hired(&db, "Nour Subject", "2026-01-05", None).await;
    contract(&db, person, "2026-01-05", None, 460000).await;
    let kind = unpaid_type(&db).await;
    leave(&db, person, kind, "2026-03-02", "approved").await;
    let run = start(&app, &hr, "2026-03").await;
    let day = 460000 - slip(&run, person)["gross_minor"].as_i64().unwrap();
    ok(
        &app,
        &hr,
        "POST",
        &format!("{}/finalize", run_path(&run)),
        None,
    )
    .await;

    let holiday = json!({ "day": "2026-03-02", "name": "Feast" });
    ok(&app, &hr, "POST", "/api/holidays", Some(holiday)).await;
    assert_eq!(owed(&db).await, [day]);
    ok(&app, &hr, "DELETE", "/api/holidays/2026-03-02", None).await;
    assert!(owed(&db).await.is_empty());
}
