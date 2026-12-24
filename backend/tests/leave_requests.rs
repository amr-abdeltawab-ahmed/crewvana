mod common;

use std::time::Duration;

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
};
use common::*;
use crewvana::{model::Locale, service::i18n::t};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

/// Nour reports to Mona, who reports to Omar. Karim shares Nour's department.
struct World {
    app: Router,
    hr: String,
    admin: String,
    nour: String,
    mona: String,
    omar: String,
    karim: String,
    boss: Uuid,
    /// Monday to Thursday of a working week at least two weeks ahead, within one year.
    days: [String; 4],
}

async fn world(db: &PgPool) -> World {
    set_up_company(db).await;
    let hr = user(db, "hr@example.com", false, true).await;
    let admin = user(db, "admin@example.com", true, false).await;
    let mut sessions = Vec::new();
    let mut people: Vec<Uuid> = Vec::new();
    for (name, email, manager) in [
        ("Omar Chief", "omar@example.com", None),
        ("Mona Boss", "mona@example.com", Some(0)),
        ("Nour Subject", "nour@example.com", Some(1)),
        ("Karim Colleague", "karim@example.com", None),
    ] {
        let account = user(db, email, false, false).await;
        let manager = manager.map(|i: usize| people[i]);
        people.push(employee(db, name, Some(account), manager).await);
        sessions.push(session(db, account).await);
    }
    sqlx::query("WITH d AS (INSERT INTO departments (name) VALUES ('Design') RETURNING id) UPDATE employees SET department_id = d.id FROM d WHERE full_name IN ('Nour Subject', 'Karim Colleague')")
        .execute(db)
        .await
        .unwrap();
    let days: Vec<String> = sqlx::query_scalar(
        "SELECT (CASE WHEN extract(year FROM m) = extract(year FROM m + 3) THEN m ELSE m + 7 END + n)::text
         FROM (SELECT date_trunc('week', current_date + 14)::date AS m) w, generate_series(0, 3) n",
    )
    .fetch_all(db)
    .await
    .unwrap();
    let [omar, mona, nour, karim] = sessions.try_into().unwrap();
    World {
        app: app(db),
        hr: session(db, hr).await,
        admin: session(db, admin).await,
        nour,
        mona,
        omar,
        karim,
        boss: people[1],
        days: days.try_into().unwrap(),
    }
}

impl World {
    async fn kind(&self, name: &str, tracks: bool, confidential: bool) -> String {
        let body = json!({
            "name": name, "paid": true, "tracks_balance": tracks, "confidential": confidential,
            "annual_half_days": 6, "accrual": "upfront", "carry_cap_half_days": 0
        });
        let made = ask(&self.app, &self.hr, "POST", "/api/leave-types", Some(body)).await;
        assert_eq!(made.status, StatusCode::CREATED, "{}", made.text);
        made.body["id"].as_str().unwrap().to_owned()
    }

    fn leave(&self, kind: &str, from: usize, to: usize) -> Value {
        json!({ "leave_type_id": kind, "start_date": self.days[from], "end_date": self.days[to] })
    }

    async fn file(&self, who: &str, body: Value) -> String {
        let made = ask(&self.app, who, "POST", "/api/leave-requests", Some(body)).await;
        assert_eq!(made.status, StatusCode::CREATED, "{}", made.text);
        format!("/api/leave-requests/{}", made.body["id"].as_str().unwrap())
    }

    async fn act(&self, who: &str, request: &str, action: &str) -> Answer {
        let path = format!("{request}/{action}");
        ask(&self.app, who, "POST", &path, Some(json!({}))).await
    }
}

async fn amounts(db: &PgPool) -> (i64, i64) {
    let sql = "SELECT coalesce(sum(pending), 0)::bigint, coalesce(sum(taken), 0)::bigint
               FROM leave_balances
               WHERE year = (SELECT extract(year FROM max(start_date)) FROM leave_requests)";
    sqlx::query_as(sql).fetch_one(db).await.unwrap()
}

/// Holds the rows that `hold` locks until both requests wait, so that they really run side by
/// side: one after the other would pass without any lock.
async fn together(
    db: &PgPool,
    hold: &'static str,
    a: impl Future<Output = Answer>,
    b: impl Future<Output = Answer>,
) -> [Answer; 2] {
    let mut held = db.begin().await.unwrap();
    sqlx::query(hold).execute(&mut *held).await.unwrap();
    let (a, b, ()) = tokio::join!(a, b, async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        held.commit().await.unwrap();
    });
    [a, b]
}

#[sqlx::test]
async fn half_days_overlap_and_the_balance_holds(db: PgPool) {
    let w = world(&db).await;
    let annual = w.kind("Annual", true, false).await;
    let unpaid = w.kind("Unpaid", false, false).await;
    let requests = "/api/leave-requests";

    let preview = "/api/leave-requests/preview";
    let body = Some(w.leave(&annual, 0, 1));
    let seen = ask(&w.app, &w.nour, "POST", preview, body).await;
    assert_eq!(seen.body["half_days"], 4, "{}", seen.text);
    assert_eq!(count(&db, "SELECT count(*) FROM leave_requests").await, 0);

    // Each fits the three days, not both, and no constraint says so: both would write the same
    // total. The row exists already (making it would make them take turns), and it is held so
    // that both read what is booked before either writes.
    let early = w.file(&w.nour, w.leave(&annual, 0, 0)).await;
    w.act(&w.nour, &early, "cancel").await;
    let [a, b] = together(
        &db,
        "SELECT 1 FROM leave_balances FOR NO KEY UPDATE",
        ask(
            &w.app,
            &w.nour,
            "POST",
            requests,
            Some(w.leave(&annual, 0, 1)),
        ),
        ask(
            &w.app,
            &w.nour,
            "POST",
            requests,
            Some(w.leave(&annual, 2, 3)),
        ),
    )
    .await;
    let mut statuses = [a.status, b.status];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::CREATED, StatusCode::CONFLICT]);
    assert_eq!(amounts(&db).await, (4, 0));

    let mut morning = w.leave(&unpaid, 0, 0);
    morning["ends_midday"] = json!(true);
    let mut afternoon = w.leave(&unpaid, 0, 0);
    afternoon["starts_midday"] = json!(true);
    w.file(&w.karim, morning).await;
    w.file(&w.karim, afternoon).await;
    let whole = Some(w.leave(&unpaid, 0, 0));
    let refused = ask(&w.app, &w.karim, "POST", requests, whole).await;
    assert_eq!(
        refused.body["error"]["code"], "leave_overlap",
        "{}",
        refused.text
    );

    // A certificate names a request of the same person only.
    for (name, status) in [
        ("Nour Subject", StatusCode::CREATED),
        ("Karim Colleague", StatusCode::UNPROCESSABLE_ENTITY),
    ] {
        let (request, nour): (Uuid, Uuid) = sqlx::query_as(
            "SELECT r.id, n.id FROM leave_requests r JOIN employees e ON e.id = r.employee_id,
                    employees n WHERE e.full_name = $1 AND n.full_name = 'Nour Subject' LIMIT 1",
        )
        .bind(name)
        .fetch_one(&db)
        .await
        .unwrap();
        let path = format!(
            "/api/employees/{nour}/documents?category=medical&name=a.pdf&leave_request_id={request}"
        );
        let upload = Request::post(path)
            .header("cookie", &w.nour)
            .body(Body::from("%PDF-1.7 sample"))
            .unwrap();
        let answer = w.app.clone().oneshot(upload).await.unwrap();
        assert_eq!(answer.status(), status, "{name}");
    }
}

#[sqlx::test]
async fn the_chain_two_decisions_and_cancelling(db: PgPool) {
    let w = world(&db).await;
    let annual = w.kind("Annual", true, false).await;
    let unpaid = w.kind("Unpaid", false, false).await;
    let request = w.file(&w.nour, w.leave(&annual, 0, 1)).await;
    let told = "SELECT count(*) FROM emails WHERE to_address = 'mona@example.com'";
    assert_eq!(count(&db, told).await, 1);

    for who in [&w.omar, &w.admin, &w.karim] {
        let answer = ask(&w.app, who, "GET", &request, None).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{}", answer.text);
    }
    let own = w.act(&w.nour, &request, "approve").await;
    assert_eq!(own.status, StatusCode::FORBIDDEN, "{}", own.text);

    // With Mona away today, Omar may decide too.
    sqlx::query(
        "INSERT INTO leave_requests (employee_id, leave_type_id, start_date, end_date, starts_midday,
             ends_midday, half_days, work_days, status, created_by, decided_at)
         SELECT $1, $2::uuid, d, d, false, false, 2, '{1}', 'approved', $1, now()
         FROM (SELECT (now() AT TIME ZONE 'Africa/Cairo')::date AS d) t",
    )
    .bind(w.boss)
    .bind(&unpaid)
    .execute(&db)
    .await
    .unwrap();
    let waiting = ask(
        &w.app,
        &w.omar,
        "GET",
        "/api/leave-requests?view=approvals",
        None,
    )
    .await;
    assert_eq!(
        waiting.body["items"].as_array().map(Vec::len),
        Some(1),
        "{}",
        waiting.text
    );

    let [a, b] = together(
        &db,
        "SELECT 1 FROM company FOR UPDATE",
        w.act(&w.omar, &request, "approve"),
        w.act(&w.hr, &request, "approve"),
    )
    .await;
    let mut statuses = [a.status, b.status];
    statuses.sort();
    assert_eq!(
        statuses,
        [StatusCode::NO_CONTENT, StatusCode::CONFLICT],
        "{} {}",
        a.text,
        b.text
    );
    assert_eq!(amounts(&db).await, (0, 4));
    // Who may decide and comes too late is told so, though the request is no longer theirs to read.
    let late = w.act(&w.omar, &request, "reject").await;
    assert_eq!(
        late.body["error"]["code"], "already_decided",
        "{}",
        late.text
    );

    let gone = w.act(&w.nour, &request, "cancel").await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT, "{}", gone.text);
    assert_eq!(amounts(&db).await, (0, 0));

    // Leave that has started is HR's to cancel.
    let started: String = sqlx::query_scalar(
        "INSERT INTO leave_requests (employee_id, leave_type_id, start_date, end_date, starts_midday,
             ends_midday, half_days, work_days, status, created_by, decided_at)
         SELECT e.id, $1::uuid, d, d, false, false, 2, '{1}', 'approved', e.id, now()
         FROM employees e, (SELECT (now() AT TIME ZONE 'Africa/Cairo')::date - 1 AS d) t
         WHERE e.full_name = 'Nour Subject' RETURNING id::text",
    )
    .bind(&unpaid)
    .fetch_one(&db)
    .await
    .unwrap();
    let started = format!("/api/leave-requests/{started}");
    let refused = w.act(&w.nour, &started, "cancel").await;
    assert_eq!(
        refused.body["error"]["code"], "leave_started",
        "{}",
        refused.text
    );
    let by_hr = w.act(&w.hr, &started, "cancel").await;
    assert_eq!(by_hr.status, StatusCode::NO_CONTENT, "{}", by_hr.text);
}

#[sqlx::test]
async fn rights_taken_away_during_a_decision_count(db: PgPool) {
    let w = world(&db).await;
    let annual = w.kind("Annual", true, false).await;
    let request = w.file(&w.nour, w.leave(&annual, 0, 0)).await;
    let mut change = db.begin().await.unwrap();
    sqlx::query("UPDATE users SET is_hr = false WHERE email = 'hr@example.com'")
        .execute(&mut *change)
        .await
        .unwrap();
    let (answer, ()) = tokio::join!(w.act(&w.hr, &request, "approve"), async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        change.commit().await.unwrap();
    });
    assert_eq!(answer.status, StatusCode::NOT_FOUND, "{}", answer.text);
    assert_eq!(amounts(&db).await, (2, 0));
}

#[sqlx::test]
async fn confidential_types_and_notes_stay_hidden(db: PgPool) {
    let w = world(&db).await;
    let secret = w.kind("Private kind", false, true).await;
    let annual = w.kind("Annual", true, false).await;
    let mut body = w.leave(&secret, 0, 0);
    body["private_note"] = json!("SENTINEL-NOTE");
    let request = w.file(&w.nour, body).await;
    let hidden = |text: &str| !text.contains("Private kind") && !text.contains("SENTINEL-NOTE");
    let calendar = format!("/api/leave-calendar?from={}&to={}", w.days[0], w.days[3]);

    let manager = ask(&w.app, &w.mona, "GET", &request, None).await;
    assert_eq!(manager.status, StatusCode::OK, "{}", manager.text);
    assert!(hidden(&manager.text), "{}", manager.text);
    let waiting = ask(&w.app, &w.karim, "GET", &calendar, None).await;
    assert_eq!(waiting.body, json!([]), "{}", waiting.text);

    let approved = w.act(&w.mona, &request, "approve").await;
    assert_eq!(approved.status, StatusCode::NO_CONTENT, "{}", approved.text);
    for who in [&w.mona, &w.karim] {
        let seen = ask(&w.app, who, "GET", &calendar, None).await;
        assert_eq!(seen.body[0]["leave_type_id"], Value::Null, "{}", seen.text);
        assert!(hidden(&seen.text), "{}", seen.text);
    }
    let mails =
        "SELECT count(*) FROM emails WHERE body LIKE '%Private kind%' OR body LIKE '%SENTINEL%'";
    assert_eq!(count(&db, mails).await, 0);

    // With no manager and no HR left, an admin decides, and sees the dates only.
    sqlx::query("UPDATE users SET disabled_at = now() WHERE email IN ('hr@example.com', 'mona@example.com', 'omar@example.com')")
        .execute(&db)
        .await
        .unwrap();
    let request = w.file(&w.nour, w.leave(&annual, 1, 1)).await;
    let seen = ask(&w.app, &w.admin, "GET", &request, None).await;
    assert_eq!(seen.body["leave_type_id"], Value::Null, "{}", seen.text);
    let decided = w.act(&w.admin, &request, "reject").await;
    assert_eq!(decided.status, StatusCode::NO_CONTENT, "{}", decided.text);
    assert_eq!(amounts(&db).await, (0, 0));
}

#[sqlx::test]
async fn people_are_told_once_and_read_only_their_own(db: PgPool) {
    let w = world(&db).await;
    let secret = w.kind("Private kind", false, true).await;
    let rows = "SELECT count(*) FROM notifications";

    // A preview is rolled back, and takes what it told with it.
    let preview = Some(w.leave(&secret, 0, 0));
    let path = "/api/leave-requests/preview";
    ask(&w.app, &w.nour, "POST", path, preview).await;
    assert_eq!(count(&db, rows).await, 0);

    let request = w.file(&w.nour, w.leave(&secret, 0, 0)).await;
    let list = "/api/notifications";
    let mona = ask(&w.app, &w.mona, "GET", list, None).await;
    assert_eq!(mona.body["unread"], 1, "{}", mona.text);
    assert_eq!(mona.body["items"][0]["kind"], "leave_asked");
    assert!(!mona.text.contains("Private kind"), "{}", mona.text);
    assert_eq!(count(&db, rows).await, 1);

    let id = json!({ "id": mona.body["items"][0]["id"] });
    let read = "/api/notifications/read";
    let other = ask(&w.app, &w.nour, "POST", read, Some(id.clone())).await;
    assert_eq!(other.status, StatusCode::NOT_FOUND, "{}", other.text);
    let own = ask(&w.app, &w.mona, "POST", read, Some(id)).await;
    assert_eq!(own.status, StatusCode::NO_CONTENT, "{}", own.text);
    let after = ask(&w.app, &w.mona, "GET", list, None).await;
    assert_eq!(after.body["unread"], 0, "{}", after.text);

    // HR files for Nour, then a holiday takes the day of both requests.
    w.act(&w.mona, &request, "approve").await;
    let mut filed = w.leave(&secret, 1, 1);
    let nour = "SELECT id FROM employees WHERE full_name = 'Nour Subject'";
    let nour: Uuid = sqlx::query_scalar(nour).fetch_one(&db).await.unwrap();
    filed["employee_id"] = json!(nour);
    w.file(&w.hr, filed).await;
    let holiday = Some(json!({ "day": w.days[0], "name": "Sample day" }));
    let added = ask(&w.app, &w.hr, "POST", "/api/holidays", holiday).await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);
    let told: Vec<String> = sqlx::query_scalar(
        "SELECT n.kind FROM notifications n JOIN users u ON u.id = n.user_id
         WHERE u.email = 'nour@example.com' ORDER BY n.id",
    )
    .fetch_all(&db)
    .await
    .unwrap();
    assert_eq!(told, ["leave_approved", "leave_filed", "leave_cancelled"]);
}

#[sqlx::test]
async fn past_days_have_a_limit_and_a_request_stays_in_one_year(db: PgPool) {
    let w = world(&db).await;
    let unpaid = w.kind("Unpaid", false, false).await;
    // Every day is a working day and everyone has long been hired, so only the limits refuse.
    sqlx::query("UPDATE company SET work_days = '{1,2,3,4,5,6,7}'")
        .execute(&db)
        .await
        .unwrap();
    sqlx::query("UPDATE employees SET hire_date = '2000-01-01'")
        .execute(&db)
        .await
        .unwrap();
    let [month, older, last_year, before, end, next]: [String; 6] = sqlx::query_scalar(
        "SELECT ARRAY[d - 30, d - 31, make_date(y - 1, 1, 1), make_date(y - 2, 12, 31),
                      make_date(y, 12, 31), make_date(y + 1, 1, 1)]::text[]
         FROM (SELECT d, extract(year FROM d)::int AS y
               FROM (SELECT (now() AT TIME ZONE 'Africa/Cairo')::date AS d) a) b",
    )
    .fetch_one(&db)
    .await
    .map(|days: Vec<String>| days.try_into().unwrap())
    .unwrap();
    let nour = "SELECT id FROM employees WHERE full_name = 'Nour Subject'";
    let nour: Uuid = sqlx::query_scalar(nour).fetch_one(&db).await.unwrap();

    let old = Some(("start_date", "too_far_back"));
    let split = Some(("end_date", "two_years"));
    for (who, from, to, refused) in [
        (&w.nour, &month, &month, None),
        (&w.nour, &older, &older, old),
        (&w.hr, &last_year, &last_year, None),
        (&w.hr, &before, &before, old),
        (&w.nour, &end, &next, split),
    ] {
        let body = json!({ "employee_id": nour, "leave_type_id": unpaid, "start_date": from, "end_date": to });
        let path = "/api/leave-requests/preview";
        let answer = ask(&w.app, who, "POST", path, Some(body)).await;
        match refused {
            None => assert_eq!(answer.status, StatusCode::OK, "{from}: {}", answer.text),
            Some((field, key)) => assert_eq!(
                answer.body["error"]["fields"][field],
                t(Locale::En, key),
                "{from}: {}",
                answer.text
            ),
        }
    }
}
