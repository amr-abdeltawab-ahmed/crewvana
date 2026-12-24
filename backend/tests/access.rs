//! Every operation against every kind of person, and a search for leaked values.

mod common;

use std::collections::BTreeSet;

use axum::{Router, http::StatusCode};
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

/// admin (no HR), HR (no record), the subject, their manager, a colleague, another
/// manager, and a stranger.
const PEOPLE: [&str; 7] = [
    "admin",
    "hr",
    "self",
    "manager",
    "colleague",
    "other",
    "anonymous",
];

/// Operation, method, path, body, then one status for each of `PEOPLE`.
type Row = (&'static str, &'static str, String, Option<Value>, [u16; 7]);

struct World {
    app: Router,
    users: [Option<Uuid>; 7],
    subject: Uuid,
    boss: Uuid,
    uninvited: Uuid,
    contract: Uuid,
    spare: Uuid,
    department: Uuid,
    position: Uuid,
    document: Uuid,
    leave_type: Uuid,
    unpaid: Uuid,
    request: Uuid,
    component: Uuid,
    rule: Uuid,
    run: Uuid,
    payslip: Uuid,
    adjustment: Uuid,
    notification: Uuid,
}

async fn world(db: &PgPool) -> World {
    set_up_company(db).await;
    let admin = user(db, "admin@example.com", true, false).await;
    let hr = user(db, "hr@example.com", false, true).await;
    let mut person = Vec::new();
    for name in ["subject", "boss", "colleague", "chief", "spare"] {
        person.push(user(db, &format!("{name}@example.com"), false, false).await);
    }
    let boss = employee(db, "Mona Boss", Some(person[1]), None).await;
    let chief = employee(db, "Omar Chief", Some(person[3]), None).await;
    let subject = employee(db, "Nour Subject", Some(person[0]), Some(boss)).await;
    employee(db, "Karim Colleague", Some(person[2]), Some(chief)).await;
    let uninvited = employee(db, "Lina New", None, None).await;
    let contract = sqlx::query_scalar(
        "INSERT INTO contracts (employee_id, kind, during, monthly_salary_minor)
         VALUES ($1, 'permanent', '[2026-01-05,2027-01-01)', 987654321) RETURNING id",
    )
    .bind(subject)
    .fetch_one(db)
    .await
    .unwrap();
    // In use by nobody, so that HR can delete them.
    let department =
        sqlx::query_scalar("INSERT INTO departments (name) VALUES ('Design') RETURNING id")
            .fetch_one(db)
            .await
            .unwrap();
    let position =
        sqlx::query_scalar("INSERT INTO positions (title) VALUES ('Designer') RETURNING id")
            .fetch_one(db)
            .await
            .unwrap();
    let document = sqlx::query_scalar(
        "INSERT INTO documents (employee_id, category, name, content_type, size, content, shared, uploaded_by)
         VALUES ($1, 'contract', 'SENTINEL-DOCUMENT.pdf', 'application/pdf', 22,
                 '%PDF-SENTINEL-DOCUMENT'::bytea, true, $2) RETURNING id",
    )
    .bind(subject)
    .bind(hr)
    .fetch_one(db)
    .await
    .unwrap();
    let leave_type = sqlx::query_scalar(
        "INSERT INTO leave_types (name, paid, tracks_balance, confidential, annual_half_days, accrual, carry_cap_half_days)
         VALUES ('Annual', true, true, false, 42, 'upfront', 10) RETURNING id",
    )
    .fetch_one(db)
    .await
    .unwrap();
    let unpaid: Uuid = sqlx::query_scalar(
        "INSERT INTO leave_types (name, paid, tracks_balance, confidential, annual_half_days, accrual, carry_cap_half_days)
         VALUES ('Private kind', false, false, true, 0, 'upfront', 0) RETURNING id",
    )
    .fetch_one(db)
    .await
    .unwrap();
    let request = sqlx::query_scalar(
        "INSERT INTO leave_requests (employee_id, leave_type_id, start_date, end_date, starts_midday, ends_midday,
             half_days, work_days, status, private_note, created_by)
         SELECT $1, $2, d, d, false, false, 2, '{1}', 'pending', 'SENTINEL-LEAVE-NOTE', $3
         FROM (SELECT date_trunc('week', current_date + 21)::date AS d) t RETURNING id",
    )
    .bind(subject)
    .bind(unpaid)
    .bind(person[0])
    .fetch_one(db)
    .await
    .unwrap();
    let notification = sqlx::query_scalar(
        "INSERT INTO notifications (user_id, kind, params, link)
         VALUES ($1, 'leave_approved', '{}', '/leave') RETURNING id",
    )
    .bind(person[0])
    .fetch_one(db)
    .await
    .unwrap();
    let component = sqlx::query_scalar(
        "INSERT INTO pay_components (name, kind, amount_minor) VALUES ('Transport', 'earning', 1) RETURNING id",
    )
    .fetch_one(db)
    .await
    .unwrap();
    let rule = sqlx::query_scalar(
        r#"INSERT INTO pay_rules (name, brackets, position, enabled)
           VALUES ('Example', '[{"over_minor":0,"rate_bp":100}]', 1, false) RETURNING id"#,
    )
    .fetch_one(db)
    .await
    .unwrap();
    let run = sqlx::query_scalar(
        "INSERT INTO payroll_runs (period, created_by) VALUES ('2026-02-01', $1) RETURNING id",
    )
    .bind(hr)
    .fetch_one(db)
    .await
    .unwrap();
    // It agrees with the contract, so that the matrix's contract writes owe no correction.
    let payslip = sqlx::query_scalar(
        "INSERT INTO payslips (run_id, employee_id, employee_name, work_days, period_half_days,
             paid_half_days, unpaid_half_days, base_minor, gross_minor, deductions_minor, net_minor)
         VALUES ($1, $2, 'Nour Subject', '{1,2,3,4,7}', 40, 40, 0, 987654321, 987654321, 0, 987654321)
         RETURNING id",
    )
    .bind(run)
    .bind(subject)
    .fetch_one(db)
    .await
    .unwrap();
    sqlx::query("UPDATE payroll_runs SET status = 'finalized', finalized_at = now()")
        .execute(db)
        .await
        .unwrap();
    let adjustment = sqlx::query_scalar(
        "INSERT INTO pay_adjustments (employee_id, amount_minor, reason, source, created_by)
         VALUES ($1, 5, 'SENTINEL-PAY-NOTE', 'manual', $2) RETURNING id",
    )
    .bind(subject)
    .bind(hr)
    .fetch_one(db)
    .await
    .unwrap();
    World {
        notification,
        unpaid,
        request,
        component,
        rule,
        run,
        payslip,
        adjustment,
        leave_type,
        document,
        department,
        position,
        app: app(db),
        users: [
            Some(admin),
            Some(hr),
            Some(person[0]),
            Some(person[1]),
            Some(person[2]),
            Some(person[3]),
            None,
        ],
        subject,
        boss,
        uninvited,
        contract,
        spare: person[4],
    }
}

const SENTINELS: [&str; 12] = [
    "SENTINEL-PAY-NOTE",
    "SENTINEL-LEAVE-NOTE",
    "SENTINEL-JOB-NOTE",
    "987654321",
    "SENTINEL-NID",
    "SENTINEL-BANK",
    "SENTINEL-ADDRESS",
    "SENTINEL-PHONE",
    "SENTINEL-EMERGENCY",
    "sentinel-personal@example.com",
    "1901-02-03",
    "SENTINEL-DOCUMENT",
];

fn private() -> Value {
    json!({
        "birth_date": "1901-02-03", "personal_email": "sentinel-personal@example.com",
        "phone": "SENTINEL-PHONE", "address": "SENTINEL-ADDRESS",
        "emergency_contact": "SENTINEL-EMERGENCY", "national_id": "SENTINEL-NID",
        "bank_account": "SENTINEL-BANK"
    })
}

#[sqlx::test]
async fn every_operation_has_an_expected_answer_for_everyone(db: PgPool) {
    let world = world(&db).await;
    let s = world.subject;
    let record = json!({ "full_name": "Nour Subject", "work_email": "nour.subject@example.com", "hire_date": "2026-01-05" });
    let new = json!({ "full_name": "Added Person", "work_email": "added@example.com", "hire_date": "2026-02-01" });
    let contract = json!({ "kind": "permanent", "start": "2026-01-05", "end": "2026-12-31", "salary_minor": 987654321 });
    let later =
        json!({ "kind": "permanent", "start": "2027-01-01", "end": null, "salary_minor": 100 });
    let password = json!({ "current": PASSWORD, "password": PASSWORD });
    let access = json!({ "is_admin": false, "is_hr": false, "disabled": false });
    let login = json!({ "email": "hr@example.com", "password": PASSWORD });

    let change = json!({ "effective_on": "2026-02-01", "manager_id": world.boss });
    let unit = |name: &str| Some(json!({ "name": name, "name_ar": null }));
    let department = format!("/api/departments/{}", world.department);
    let position = format!("/api/positions/{}", world.position);

    let kind = |name: &str| {
        Some(
            json!({ "name": name, "paid": true, "tracks_balance": true, "confidential": false,
                     "annual_half_days": 42, "accrual": "upfront", "carry_cap_half_days": 10 }),
        )
    };
    let holiday = json!({ "day": "2026-03-01", "name": "Day off" });
    let week = json!({ "name": "Sample Harbor Studio", "time_zone": "Africa/Cairo", "work_days": [1, 2, 3, 4, 7] });
    let adjustment = json!({ "leave_type_id": world.leave_type, "year": 2026, "half_days": 2, "reason": "opening" });

    let day: String =
        sqlx::query_scalar("SELECT date_trunc('week', current_date + 14)::date::text")
            .fetch_one(&db)
            .await
            .unwrap();
    let leave = json!({ "employee_id": s, "leave_type_id": world.unpaid, "start_date": day, "end_date": day });
    let request = format!("/api/leave-requests/{}", world.request);
    #[rustfmt::skip]
    let table: Vec<Row> = vec![
        ("GET /api/setup", "GET", "/api/setup".into(), None, [200; 7]),
        ("POST /api/setup", "POST", "/api/setup".into(), Some(company("z@example.com")), [409; 7]),
        ("POST /api/auth/login", "POST", "/api/auth/login".into(), Some(login), [200; 7]),
        ("POST /api/auth/logout", "POST", "/api/auth/logout".into(), None, [204; 7]),
        ("POST /api/auth/forgot", "POST", "/api/auth/forgot".into(), Some(json!({ "email": "x@example.com" })), [204; 7]),
        ("POST /api/auth/password", "POST", "/api/auth/password".into(), Some(password), [200, 200, 200, 200, 200, 200, 401]),
        ("GET /api/auth/tokens/{token}", "GET", "/api/auth/tokens/nothing".into(), None, [404; 7]),
        ("POST /api/auth/tokens/{token}", "POST", "/api/auth/tokens/nothing".into(), Some(json!({ "password": PASSWORD })), [404; 7]),
        ("GET /api/me", "GET", "/api/me".into(), None, [200, 200, 200, 200, 200, 200, 401]),
        ("PATCH /api/me", "PATCH", "/api/me".into(), Some(json!({ "locale": "en" })), [200, 200, 200, 200, 200, 200, 401]),
        ("GET /api/users", "GET", "/api/users".into(), None, [200, 403, 403, 403, 403, 403, 401]),
        ("PATCH /api/users/{id}", "PATCH", format!("/api/users/{}", world.spare), Some(access), [204, 403, 403, 403, 403, 403, 401]),
        ("GET /api/employees", "GET", "/api/employees".into(), None, [200, 200, 200, 200, 200, 200, 401]),
        ("POST /api/employees", "POST", "/api/employees".into(), Some(new), [403, 201, 403, 403, 403, 403, 401]),
        ("GET /api/employees/{id}", "GET", format!("/api/employees/{s}"), None, [200, 200, 200, 200, 200, 200, 401]),
        ("PATCH /api/employees/{id}", "PATCH", format!("/api/employees/{s}"), Some(record), [403, 200, 403, 403, 403, 403, 401]),
        ("GET /api/employees/{id}/private", "GET", format!("/api/employees/{s}/private"), None, [404, 200, 200, 404, 404, 404, 401]),
        ("PUT /api/employees/{id}/private", "PUT", format!("/api/employees/{s}/private"), Some(private()), [404, 200, 200, 404, 404, 404, 401]),
        ("GET /api/employees/{id}/contracts", "GET", format!("/api/employees/{s}/contracts"), None, [404, 200, 200, 404, 404, 404, 401]),
        ("POST /api/employees/{id}/contracts", "POST", format!("/api/employees/{s}/contracts"), Some(later), [404, 204, 403, 404, 404, 404, 401]),
        ("PATCH /api/contracts/{id}", "PATCH", format!("/api/contracts/{}", world.contract), Some(contract), [404, 204, 403, 404, 404, 404, 401]),
        ("POST /api/employees/{id}/invite", "POST", format!("/api/employees/{}/invite", world.uninvited), None, [201, 201, 403, 403, 403, 403, 401]),
        ("POST /api/employees/{id}/job-changes", "POST", format!("/api/employees/{s}/job-changes"), Some(change), [404, 204, 403, 403, 404, 404, 401]),
        ("GET /api/employees/{id}/job-changes", "GET", format!("/api/employees/{s}/job-changes"), None, [404, 200, 200, 200, 404, 404, 401]),
        ("GET /api/employees/{id}/documents", "GET", format!("/api/employees/{s}/documents"), None, [404, 200, 200, 404, 404, 404, 401]),
        ("POST /api/employees/{id}/documents", "POST", format!("/api/employees/{s}/documents"), None, [404, 422, 422, 404, 404, 404, 401]),
        ("GET /api/documents/{id}", "GET", format!("/api/documents/{}", world.document), None, [404, 200, 200, 404, 404, 404, 401]),
        ("DELETE /api/documents/{id}", "DELETE", format!("/api/documents/{}", world.document), None, [404, 204, 404, 404, 404, 404, 401]),
        ("GET /api/departments", "GET", "/api/departments".into(), None, [200, 200, 200, 200, 200, 200, 401]),
        ("POST /api/departments", "POST", "/api/departments".into(), unit("Sales"), [403, 201, 403, 403, 403, 403, 401]),
        ("PATCH /api/departments/{id}", "PATCH", department.clone(), unit("Studio"), [403, 200, 403, 403, 403, 403, 401]),
        ("DELETE /api/departments/{id}", "DELETE", department, None, [403, 204, 403, 403, 403, 403, 401]),
        ("GET /api/positions", "GET", "/api/positions".into(), None, [200, 200, 200, 200, 200, 200, 401]),
        ("POST /api/positions", "POST", "/api/positions".into(), unit("Editor"), [403, 201, 403, 403, 403, 403, 401]),
        ("PATCH /api/positions/{id}", "PATCH", position.clone(), unit("Artist"), [403, 200, 403, 403, 403, 403, 401]),
        ("DELETE /api/positions/{id}", "DELETE", position, None, [403, 204, 403, 403, 403, 403, 401]),
        ("GET /api/org", "GET", "/api/org".into(), None, [200, 200, 200, 200, 200, 200, 401]),
        ("GET /api/leave-types", "GET", "/api/leave-types".into(), None, [200, 200, 200, 200, 200, 200, 401]),
        ("POST /api/leave-types", "POST", "/api/leave-types".into(), kind("Study"), [403, 201, 403, 403, 403, 403, 401]),
        ("PATCH /api/leave-types/{id}", "PATCH", format!("/api/leave-types/{}", world.leave_type), kind("Yearly"), [403, 200, 403, 403, 403, 403, 401]),
        ("GET /api/holidays", "GET", "/api/holidays".into(), None, [200, 200, 200, 200, 200, 200, 401]),
        ("POST /api/holidays", "POST", "/api/holidays".into(), Some(holiday), [403, 201, 403, 403, 403, 403, 401]),
        ("DELETE /api/holidays/{day}", "DELETE", "/api/holidays/2026-03-01".into(), None, [403, 204, 403, 403, 403, 403, 401]),
        ("PUT /api/company", "PUT", "/api/company".into(), Some(week), [200, 200, 403, 403, 403, 403, 401]),
        ("GET /api/employees/{id}/balances", "GET", format!("/api/employees/{s}/balances"), None, [404, 200, 200, 200, 404, 404, 401]),
        ("POST /api/employees/{id}/balances/adjust", "POST", format!("/api/employees/{s}/balances/adjust"), Some(adjustment), [404, 204, 403, 403, 404, 404, 401]),
        ("POST /api/leave-requests/preview", "POST", "/api/leave-requests/preview".into(), Some(leave.clone()), [404, 200, 200, 403, 404, 404, 401]),
        ("POST /api/leave-requests", "POST", "/api/leave-requests".into(), Some(leave), [404, 201, 409, 403, 404, 404, 401]),
        ("GET /api/leave-requests", "GET", format!("/api/leave-requests?employee_id={s}"), None, [404, 200, 200, 200, 404, 404, 401]),
        ("GET /api/leave-requests/{id}", "GET", request.clone(), None, [404, 200, 200, 200, 404, 404, 401]),
        ("POST /api/leave-requests/{id}/approve", "POST", format!("{request}/approve"), Some(json!({})), [404, 204, 403, 409, 404, 404, 401]),
        ("POST /api/leave-requests/{id}/reject", "POST", format!("{request}/reject"), Some(json!({})), [404, 409, 403, 409, 404, 404, 401]),
        ("POST /api/leave-requests/{id}/cancel", "POST", format!("{request}/cancel"), None, [404, 204, 409, 409, 404, 404, 401]),
        ("GET /api/pay-components", "GET", "/api/pay-components".into(), None, [403, 200, 403, 403, 403, 403, 401]),
        ("POST /api/pay-components", "POST", "/api/pay-components".into(), Some(json!({ "name": "Meals", "kind": "earning", "amount_minor": 1 })), [403, 201, 403, 403, 403, 403, 401]),
        ("PATCH /api/pay-components/{id}", "PATCH", format!("/api/pay-components/{}", world.component), Some(json!({ "name": "Travel", "kind": "earning", "amount_minor": 1 })), [403, 200, 403, 403, 403, 403, 401]),
        ("GET /api/pay-rules", "GET", "/api/pay-rules".into(), None, [403, 200, 403, 403, 403, 403, 401]),
        ("POST /api/pay-rules", "POST", "/api/pay-rules".into(), Some(json!({ "name": "Levy", "brackets": [{ "over_minor": 0, "rate_bp": 1 }], "position": 2, "enabled": false })), [403, 201, 403, 403, 403, 403, 401]),
        ("PATCH /api/pay-rules/{id}", "PATCH", format!("/api/pay-rules/{}", world.rule), Some(json!({ "name": "Levy", "brackets": [{ "over_minor": 0, "rate_bp": 1 }], "position": 1, "enabled": false })), [403, 200, 403, 403, 403, 403, 401]),
        ("GET /api/employees/{id}/components", "GET", format!("/api/employees/{s}/components"), None, [404, 200, 404, 404, 404, 404, 401]),
        ("PUT /api/employees/{id}/components", "PUT", format!("/api/employees/{s}/components"), Some(json!({ "component_ids": [] })), [404, 204, 404, 404, 404, 404, 401]),
        ("GET /api/pay-adjustments", "GET", "/api/pay-adjustments".into(), None, [403, 200, 403, 403, 403, 403, 401]),
        ("POST /api/pay-adjustments", "POST", "/api/pay-adjustments".into(), Some(json!({ "employee_id": s, "amount_minor": 1, "reason": "bonus" })), [403, 201, 403, 403, 403, 403, 401]),
        ("DELETE /api/pay-adjustments/{id}", "DELETE", format!("/api/pay-adjustments/{}", world.adjustment), None, [403, 204, 403, 403, 403, 403, 401]),
        ("GET /api/payroll-runs", "GET", "/api/payroll-runs".into(), None, [403, 200, 403, 403, 403, 403, 401]),
        ("POST /api/payroll-runs", "POST", "/api/payroll-runs".into(), Some(json!({ "period": "2026-01" })), [403, 409, 403, 403, 403, 403, 401]),
        ("GET /api/payroll-runs/{id}", "GET", format!("/api/payroll-runs/{}", world.run), None, [403, 200, 403, 403, 403, 403, 401]),
        ("DELETE /api/payroll-runs/{id}", "DELETE", format!("/api/payroll-runs/{}", world.run), None, [403, 409, 403, 403, 403, 403, 401]),
        ("POST /api/payroll-runs/{id}/recalculate", "POST", format!("/api/payroll-runs/{}/recalculate", world.run), None, [403, 409, 403, 403, 403, 403, 401]),
        ("POST /api/payroll-runs/{id}/finalize", "POST", format!("/api/payroll-runs/{}/finalize", world.run), None, [403, 409, 403, 403, 403, 403, 401]),
        ("GET /api/payroll-runs/{id}/export.csv", "GET", format!("/api/payroll-runs/{}/export.csv", world.run), None, [403, 200, 403, 403, 403, 403, 401]),
        ("GET /api/payslips", "GET", format!("/api/payslips?employee_id={s}"), None, [404, 200, 200, 404, 404, 404, 401]),
        ("GET /api/payslips/{id}", "GET", format!("/api/payslips/{}", world.payslip), None, [404, 200, 200, 404, 404, 404, 401]),
        ("GET /api/payslips/{id}/pdf", "GET", format!("/api/payslips/{}/pdf", world.payslip), None, [404, 200, 200, 404, 404, 404, 401]),
        ("GET /api/leave-calendar", "GET", format!("/api/leave-calendar?from={day}&to={day}"), None, [200, 200, 200, 200, 200, 200, 401]),
        ("GET /api/audit", "GET", "/api/audit".into(), None, [200, 200, 403, 403, 403, 403, 401]),
        ("GET /api/notifications", "GET", "/api/notifications".into(), None, [200, 200, 200, 200, 200, 200, 401]),
        ("POST /api/notifications/read", "POST", "/api/notifications/read".into(), Some(json!({ "id": world.notification })), [404, 404, 204, 404, 404, 404, 401]),
        // Last, as they change the subject; the day is far off, so that everyone stays signed in.
        ("POST /api/employees/{id}/leaving", "POST", format!("/api/employees/{s}/leaving"), Some(json!({ "last_day": "2099-12-31", "manager_id": null, "end_access": false })), [403, 204, 403, 403, 403, 403, 401]),
        ("DELETE /api/employees/{id}/leaving", "DELETE", format!("/api/employees/{s}/leaving"), None, [403, 204, 403, 403, 403, 403, 401]),
        ("POST /api/employees/{id}/erase", "POST", format!("/api/employees/{s}/erase"), Some(json!({ "confirm": "Nour Subject" })), [403, 409, 403, 403, 403, 403, 401]),
    ];

    // An operation without a row fails here.
    let document = serde_json::to_value(crewvana::openapi()).unwrap();
    let described: BTreeSet<String> = document["paths"]
        .as_object()
        .unwrap()
        .iter()
        .flat_map(|(path, operations)| {
            let methods = operations.as_object().unwrap().keys();
            methods.map(move |method| format!("{} {path}", method.to_uppercase()))
        })
        .collect();
    let tabled: BTreeSet<String> = table.iter().map(|row| row.0.to_owned()).collect();
    assert_eq!(described, tabled);

    // HR writes the private data first, so that the subject's identical write changes nothing.
    let hr = session(&db, world.users[1].unwrap()).await;
    let path = format!("/api/employees/{s}/private");
    assert_eq!(
        ask(&world.app, &hr, "PUT", &path, Some(private()))
            .await
            .status,
        StatusCode::OK
    );

    let version = ask(&world.app, &hr, "GET", &path, None).await.body["version"].clone();

    for (operation, method, path, mut body, expected) in table {
        if operation == "PUT /api/employees/{id}/private" {
            body.as_mut().unwrap()["version"] = version.clone();
        }
        let mut got = [0; 7];
        for (i, user) in world.users.iter().enumerate() {
            let cookie = match user {
                Some(user) => session(&db, *user).await,
                None => String::new(),
            };
            let answer = ask(&world.app, &cookie, method, &path, body.clone()).await;
            got[i] = answer.status.as_u16();
            // A second contract for the same days overlaps; undo it for the next person.
            if operation == "POST /api/employees/{id}/contracts" {
                sqlx::query("DELETE FROM contracts WHERE monthly_salary_minor = 100")
                    .execute(&db)
                    .await
                    .unwrap();
            }
        }
        assert_eq!(got, expected, "{operation} for {PEOPLE:?}");
    }
}

#[sqlx::test]
async fn private_values_reach_nobody_without_the_grant(db: PgPool) {
    let world = world(&db).await;
    let s = world.subject;
    let hr = session(&db, world.users[1].unwrap()).await;
    let path = format!("/api/employees/{s}/private");
    let answer = ask(&world.app, &hr, "PUT", &path, Some(private())).await;
    assert_eq!(answer.status, StatusCode::OK);
    let jobs = format!("/api/employees/{s}/job-changes");
    let change = json!({ "effective_on": "2026-02-01", "manager_id": world.boss, "note": "SENTINEL-JOB-NOTE" });
    let answer = ask(&world.app, &hr, "POST", &jobs, Some(change)).await;
    assert_eq!(answer.status, StatusCode::NO_CONTENT, "{}", answer.text);
    // Things HR does that write to the log, and an error about the salary itself.
    ask(&world.app, &hr, "GET", &path, None).await;
    let overlap =
        json!({ "kind": "intern", "start": "2026-03-01", "end": null, "salary_minor": 987654321 });
    let contracts = format!("/api/employees/{s}/contracts");
    let refused = ask(&world.app, &hr, "POST", &contracts, Some(overlap)).await;
    assert_eq!(refused.body["error"]["code"], "contract_overlap");
    assert!(
        !SENTINELS.iter().any(|v| refused.text.contains(v)),
        "{}",
        refused.text
    );

    let (from, to): (String, String) =
        sqlx::query_as("SELECT current_date::text, (current_date + 60)::text")
            .fetch_one(&db)
            .await
            .unwrap();
    let reads = [
        "/api/me".to_owned(),
        "/api/users".to_owned(),
        "/api/audit".to_owned(),
        "/api/notifications".to_owned(),
        "/api/org".to_owned(),
        "/api/departments".to_owned(),
        "/api/positions".to_owned(),
        "/api/employees".to_owned(),
        "/api/employees?search=Nour".to_owned(),
        "/api/employees?search=987654321".to_owned(),
        "/api/employees?search=SENTINEL".to_owned(),
        format!("/api/employees/{s}"),
        path.clone(),
        contracts.clone(),
        jobs.clone(),
        format!("/api/employees/{s}/documents"),
        format!("/api/documents/{}", world.document),
        "/api/pay-components".to_owned(),
        "/api/pay-rules".to_owned(),
        "/api/pay-adjustments".to_owned(),
        "/api/payroll-runs".to_owned(),
        format!("/api/payroll-runs/{}", world.run),
        format!("/api/payroll-runs/{}/export.csv", world.run),
        "/api/payslips".to_owned(),
        format!("/api/payslips?employee_id={s}"),
        format!("/api/payslips/{}", world.payslip),
        format!("/api/payslips/{}/pdf", world.payslip),
        format!("/api/employees/{s}/components"),
        "/api/leave-types".to_owned(),
        "/api/holidays".to_owned(),
        format!("/api/employees/{s}/balances"),
        "/api/leave-requests".to_owned(),
        "/api/leave-requests?view=approvals".to_owned(),
        format!("/api/leave-requests?employee_id={s}"),
        format!("/api/leave-requests/{}", world.request),
        format!("/api/leave-calendar?from={from}&to={to}"),
    ];
    for who in [0, 3, 4, 5, 6] {
        let cookie = match world.users[who] {
            Some(user) => session(&db, user).await,
            None => String::new(),
        };
        for read in &reads {
            let answer = ask(&world.app, &cookie, "GET", read, None).await;
            let leaked: Vec<_> = SENTINELS
                .iter()
                .filter(|v| answer.text.contains(*v))
                .collect();
            assert!(
                leaked.is_empty(),
                "{} saw {leaked:?} at {read}",
                PEOPLE[who]
            );
            assert!(
                !read.contains("search=9")
                    || answer.status != StatusCode::OK
                    || answer.body["items"] == json!([])
            );
        }
    }
    let audit = ask(&world.app, &hr, "GET", "/api/audit", None).await;
    assert!(audit.text.contains("private.viewed") && audit.text.contains("national_id"));
    assert!(
        !SENTINELS.iter().any(|v| audit.text.contains(v)),
        "{}",
        audit.text
    );
}
