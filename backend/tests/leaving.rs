//! Leaving: access that ends by date, what follows the last day, erasure, and no lockout.

mod common;

use axum::{Router, http::StatusCode};
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

async fn text(db: &PgPool, sql: &'static str) -> String {
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

async fn leaving(
    app: &Router,
    who: &str,
    employee: Uuid,
    last: &str,
    manager: Value,
) -> (u16, Value) {
    let body = json!({ "last_day": last, "manager_id": manager, "end_access": false });
    let path = format!("/api/employees/{employee}/leaving");
    let answer = ask(app, who, "POST", &path, Some(body)).await;
    (answer.status.as_u16(), answer.body)
}

async fn me(app: &Router, who: &str) -> StatusCode {
    ask(app, who, "GET", "/api/me", None).await.status
}

#[sqlx::test]
async fn access_ends_by_date_and_later_leave_is_released(db: PgPool) {
    set_up_company(&db).await;
    let app = app(&db);
    let hr = user(&db, "hr@example.com", true, true).await;
    let hr = session(&db, hr).await;
    let lena = user(&db, "lena.leaver@example.com", false, false).await;
    let old = session(&db, lena).await;
    let leaver = employee(&db, "Lena Leaver", Some(lena), None).await;
    let report = employee(&db, "Sami Report", None, Some(leaver)).await;
    let boss = employee(&db, "Mona Boss", None, None).await;
    let kind: Uuid = sqlx::query_scalar(
        "INSERT INTO leave_types (name, paid, tracks_balance, confidential, annual_half_days, accrual, carry_cap_half_days)
         VALUES ('Annual', true, true, false, 42, 'upfront', 0) RETURNING id",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    // A Monday next June; the company works Sunday to Thursday.
    let monday: time::Date = sqlx::query_scalar(
        "SELECT date_trunc('week', make_date(extract(year FROM now())::int + 1, 6, 8))::date",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    let day = |n: i64| (monday + time::Duration::days(n)).to_string();
    for (start, end) in [(day(0), day(2)), (day(7), day(7))] {
        let body = json!({ "employee_id": leaver, "leave_type_id": kind, "start_date": start, "end_date": end });
        let answer = ask(&app, &hr, "POST", "/api/leave-requests", Some(body)).await;
        assert_eq!(answer.status, StatusCode::CREATED, "{}", answer.text);
    }

    let (status, body) = leaving(&app, &hr, leaver, &day(1), Value::Null).await;
    assert_eq!(status, 422);
    assert!(body["error"]["fields"]["manager_id"].is_string(), "{body}");
    assert_eq!(
        leaving(&app, &hr, leaver, &day(1), json!(boss)).await.0,
        204
    );
    let moved: (Uuid, i64) = sqlx::query_as(
        "SELECT manager_id, (SELECT count(*) FROM job_changes WHERE employee_id = e.id)
         FROM employees e WHERE id = $1",
    )
    .bind(report)
    .fetch_one(&db)
    .await
    .unwrap();
    assert_eq!(moved, (boss, 1));
    // Monday to Wednesday ends on Tuesday; the next week's day is gone.
    let kept = "SELECT string_agg(status || ' ' || half_days, ', ' ORDER BY start_date) FROM leave_requests";
    assert_eq!(text(&db, kept).await, "pending 4, cancelled 2");
    assert_eq!(
        count(&db, "SELECT sum(pending + taken) FROM leave_balances").await,
        4
    );
    assert_eq!(me(&app, &old).await, StatusCode::OK);

    // Time passes, and nothing else runs.
    sqlx::query("UPDATE employees SET last_day = current_date - 2 WHERE id = $1")
        .bind(leaver)
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(me(&app, &old).await, StatusCode::UNAUTHORIZED);
    let login = json!({ "email": "lena.leaver@example.com", "password": PASSWORD });
    let answer = ask(&app, "", "POST", "/api/auth/login", Some(login)).await;
    assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
    let today = text(&db, "SELECT current_date::text").await;
    let change = json!({ "effective_on": today, "manager_id": boss });
    let path = format!("/api/employees/{leaver}/job-changes");
    let answer = ask(&app, &hr, "POST", &path, Some(change)).await;
    assert!(
        answer.body["error"]["fields"]["effective_on"].is_string(),
        "{}",
        answer.text
    );

    let path = format!("/api/employees/{leaver}/leaving");
    let undone = ask(&app, &hr, "DELETE", &path, None).await;
    assert_eq!(undone.status, StatusCode::NO_CONTENT, "{}", undone.text);
    assert_eq!(me(&app, &old).await, StatusCode::OK);
    // A last day that has passed when recorded: the old cookie is refused at once.
    let past = text(&db, "SELECT (current_date - 2)::text").await;
    assert_eq!(leaving(&app, &hr, leaver, &past, Value::Null).await.0, 204);
    assert_eq!(me(&app, &old).await, StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn a_past_last_day_corrects_a_finalized_month(db: PgPool) {
    set_up_company(&db).await;
    let app = app(&db);
    let hr = user(&db, "hr@example.com", true, true).await;
    let hr = session(&db, hr).await;
    let leaver = employee(&db, "Lena Leaver", None, None).await;
    sqlx::query(
        "INSERT INTO contracts (employee_id, kind, during, monthly_salary_minor)
         VALUES ($1, 'permanent', '[2026-01-05,)', 300000)",
    )
    .bind(leaver)
    .execute(&db)
    .await
    .unwrap();
    let month = "SELECT to_char(current_date - interval '1 month', 'YYYY-MM')";
    let month = text(&db, month).await;
    let body = json!({ "period": month });
    let run = ask(&app, &hr, "POST", "/api/payroll-runs", Some(body)).await;
    let path = format!(
        "/api/payroll-runs/{}/finalize",
        run.body["id"].as_str().unwrap()
    );
    let done = ask(&app, &hr, "POST", &path, None).await;
    assert_eq!(done.status, StatusCode::NO_CONTENT, "{}", done.text);

    assert_eq!(
        leaving(&app, &hr, leaver, &format!("{month}-10"), Value::Null)
            .await
            .0,
        204
    );
    let owed =
        "SELECT coalesce(sum(amount_minor), 0)::bigint FROM pay_adjustments WHERE run_id IS NULL";
    assert!(count(&db, owed).await < 0);
    let path = format!("/api/employees/{leaver}/leaving");
    ask(&app, &hr, "DELETE", &path, None).await;
    assert_eq!(count(&db, owed).await, 0);
}

#[sqlx::test]
async fn erasure_removes_what_is_personal_and_keeps_the_records(db: PgPool) {
    set_up_company(&db).await;
    let app = app(&db);
    let admin = user(&db, "hr@example.com", true, true).await;
    let hr = session(&db, admin).await;
    let own = employee(&db, "Hoda Hr", Some(admin), None).await;
    let lena = user(&db, "lena.leaver@example.com", false, false).await;
    let leaver = employee(&db, "Lena Leaver", Some(lena), None).await;
    let private = json!({ "phone": "555", "personal_email": "lena@home.example.com" });
    let path = format!("/api/employees/{leaver}/private");
    ask(&app, &hr, "PUT", &path, Some(private)).await;
    let today = text(&db, "SELECT current_date::text").await;
    let change = json!({ "effective_on": "2026-02-01", "note": "a note" });
    let jobs = format!("/api/employees/{leaver}/job-changes");
    ask(&app, &hr, "POST", &jobs, Some(change)).await;
    for sql in [
        "INSERT INTO documents (employee_id, category, name, content_type, size, content, shared, uploaded_by)
         SELECT id, 'other', 'a.pdf', 'application/pdf', 4, '%PDF'::bytea, true, user_id FROM employees WHERE full_name = 'Lena Leaver'",
        "INSERT INTO emails (to_address, subject, body) VALUES ('lena@home.example.com', 's', 'b'), ('other@example.com', 's', 'b')",
        "INSERT INTO notifications (user_id, kind, params, link)
         SELECT id, 'leave_asked', '{\"name\": \"Lena Leaver\"}', '/leave' FROM users",
        "INSERT INTO payroll_runs (period, created_by) SELECT '2026-02-01', id FROM users LIMIT 1",
        "INSERT INTO payslips (run_id, employee_id, employee_name, work_days, period_half_days,
             paid_half_days, unpaid_half_days, base_minor, gross_minor, deductions_minor, net_minor)
         SELECT r.id, e.id, e.full_name, '{1}', 2, 2, 0, 1, 1, 0, 1
         FROM payroll_runs r, employees e WHERE e.full_name = 'Lena Leaver'",
    ] {
        sqlx::query(sql).execute(&db).await.unwrap();
    }
    let erase = async |who: Uuid, name: &str| {
        let path = format!("/api/employees/{who}/erase");
        ask(&app, &hr, "POST", &path, Some(json!({ "confirm": name }))).await
    };
    assert_eq!(erase(own, "Hoda Hr").await.status, StatusCode::FORBIDDEN);
    // Not on the last day itself.
    assert_eq!(leaving(&app, &hr, leaver, &today, Value::Null).await.0, 204);
    assert_eq!(
        erase(leaver, "Lena Leaver").await.body["error"]["code"],
        "not_left"
    );
    assert_eq!(
        leaving(&app, &hr, leaver, "2026-03-31", Value::Null)
            .await
            .0,
        204
    );
    assert_eq!(
        erase(leaver, "Lena").await.status,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    let done = erase(leaver, "Lena Leaver").await;
    assert_eq!(done.status, StatusCode::NO_CONTENT, "{}", done.text);

    let left = "SELECT (SELECT count(*) FROM users WHERE email LIKE 'lena%')
         + (SELECT count(*) FROM employee_private) + (SELECT count(*) FROM documents)
         + (SELECT count(*) FROM emails WHERE to_address LIKE 'lena%')
         + (SELECT count(*) FROM notifications WHERE params->>'name' = 'Lena Leaver')
         + (SELECT count(*) FROM job_changes WHERE note IS NOT NULL)
         + (SELECT count(*) FROM employees WHERE full_name LIKE 'Lena%' OR work_email LIKE 'lena%')";
    assert_eq!(count(&db, left).await, 0);
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM emails WHERE to_address = 'other@example.com'"
        )
        .await,
        1
    );
    let name = "SELECT full_name FROM employees WHERE erased_at IS NOT NULL";
    assert!(text(&db, name).await.starts_with("Former employee #"));
    assert_eq!(
        text(&db, "SELECT employee_name FROM payslips").await,
        "Lena Leaver"
    );
    assert_eq!(erase(leaver, "x").await.body["error"]["code"], "erased");
    // The history is still closed to every other change.
    let edit = sqlx::query("UPDATE job_changes SET note = 'x'")
        .execute(&db)
        .await;
    assert!(edit.is_err());
}

#[sqlx::test]
async fn two_recording_each_other_cannot_lock_the_company_out(db: PgPool) {
    set_up_company(&db).await;
    let app = app(&db);
    let one = user(&db, "one@example.com", true, true).await;
    let two = user(&db, "two@example.com", true, true).await;
    let first = employee(&db, "One Hr", Some(one), None).await;
    let second = employee(&db, "Two Hr", Some(two), None).await;
    let (one_session, two_session) = (session(&db, one).await, session(&db, two).await);
    // Holding the log open stops each just before it commits: without the lock both would
    // by then have found the other still staying.
    let mut gate = db.begin().await.unwrap();
    sqlx::query("LOCK TABLE audit_log IN EXCLUSIVE MODE")
        .execute(&mut *gate)
        .await
        .unwrap();
    let release = async {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        gate.commit().await.unwrap();
    };
    let (a, b, ()) = tokio::join!(
        leaving(&app, &one_session, second, "2099-12-31", Value::Null),
        leaving(&app, &two_session, first, "2099-12-31", Value::Null),
        release,
    );
    let mut got = [a.0, b.0];
    got.sort_unstable();
    assert_eq!(got, [204, 409], "{} {}", a.1, b.1);
    // Nor can the one who is leaving take the rights of the one who stays.
    let (leaving_session, stays) = match a.0 {
        204 => (two_session, one),
        _ => (one_session, two),
    };
    let access = json!({ "is_admin": false, "is_hr": true, "disabled": false });
    let path = format!("/api/users/{stays}");
    let answer = ask(&app, &leaving_session, "PATCH", &path, Some(access)).await;
    assert_eq!(
        answer.body["error"]["code"], "last_admin",
        "{}",
        answer.text
    );
}
