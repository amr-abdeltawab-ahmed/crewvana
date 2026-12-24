mod common;

use std::sync::Mutex;

use axum::http::StatusCode;
use common::*;
use crewvana::worker::send_due;
use serde_json::json;
use sqlx::PgPool;

#[sqlx::test]
async fn contracts_never_overlap_and_sealed_values_stay_sealed(db: PgPool) {
    let app = app(&db);
    set_up_company(&db).await;
    let hr = user(&db, "hr@example.com", false, true).await;
    let hr = session(&db, hr).await;
    let new = json!({
        "full_name": "Nour Adel", "work_email": "Nour@Example.com", "hire_date": "2026-01-05",
        "contract": { "kind": "fixed_term", "salary_minor": 460000 }
    });
    let created = ask(&app, &hr, "POST", "/api/employees", Some(new)).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let id = created.body["id"].as_str().unwrap();

    // Two at once: the database lets one in.
    let path = format!("/api/employees/{id}/contracts");
    let contracts = ask(&app, &hr, "GET", &path, None).await.body;
    let first = contracts[0]["id"].as_str().unwrap().to_owned();
    let end = json!({ "kind": "fixed_term", "start": "2026-01-05", "end": "2026-06-30", "salary_minor": 460000 });
    let change = format!("/api/contracts/{first}");
    assert_eq!(
        ask(&app, &hr, "PATCH", &change, Some(end)).await.status,
        StatusCode::NO_CONTENT
    );
    let next = |start: &str| {
        Some(json!({ "kind": "permanent", "start": start, "end": null, "salary_minor": 500000 }))
    };
    let (one, two) = tokio::join!(
        ask(&app, &hr, "POST", &path, next("2026-07-01")),
        ask(&app, &hr, "POST", &path, next("2026-08-01")),
    );
    let mut statuses = [one.status, two.status];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::NO_CONTENT, StatusCode::CONFLICT]);
    let touching = ask(&app, &hr, "POST", &path, next("2026-06-30")).await;
    assert_eq!(touching.body["error"]["code"], "contract_overlap");

    let private = format!("/api/employees/{id}/private");
    let body =
        json!({ "national_id": "29901011234567", "bank_account": "EG38001900050000000026318" });
    assert_eq!(
        ask(&app, &hr, "PUT", &private, Some(body)).await.status,
        StatusCode::OK
    );
    let (national, bank): (Vec<u8>, Vec<u8>) =
        sqlx::query_as("SELECT national_id_sealed, bank_account_sealed FROM employee_private")
            .fetch_one(&db)
            .await
            .unwrap();
    for (sealed, plain) in [(national, "29901011234567"), (bank, "0000000026318")] {
        assert!(!sealed.windows(plain.len()).any(|w| w == plain.as_bytes()));
    }
    let read = ask(&app, &hr, "GET", &private, None).await;
    assert_eq!(read.body["national_id"], "29901011234567");
}

#[sqlx::test]
async fn the_audit_log_cannot_be_changed(db: PgPool) {
    sqlx::query("INSERT INTO audit_log (actor_user_id, action, entity, fields) VALUES (uuidv7(), 'x', 'x', '{}')")
        .execute(&db)
        .await
        .unwrap();
    for sql in [
        "UPDATE audit_log SET action = 'y'",
        "DELETE FROM audit_log",
        "TRUNCATE audit_log",
    ] {
        assert!(sqlx::query(sql).execute(&db).await.is_err(), "{sql}");
    }
}

#[sqlx::test]
async fn two_workers_send_each_email_once(db: PgPool) {
    sqlx::query("INSERT INTO emails (to_address, subject, body) SELECT n || '@example.com', 's', 'b' FROM generate_series(1, 30) n")
        .execute(&db)
        .await
        .unwrap();
    let sent = Mutex::new(Vec::new());
    let send = |email: crewvana::model::events::Email| {
        let sent = &sent;
        async move {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            sent.lock().unwrap().push(email.to_address);
            Ok(())
        }
    };
    let (one, two) = tokio::join!(send_due(&db, send), send_due(&db, send));
    one.unwrap();
    two.unwrap();
    let mut sent = sent.into_inner().unwrap();
    sent.sort();
    sent.dedup();
    assert_eq!(sent.len(), 30);
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM emails WHERE sent_at IS NOT NULL AND attempts = 1"
        )
        .await,
        30
    );

    assert_eq!(
        count(&db, "SELECT count(*) FROM emails WHERE body <> ''").await,
        0,
        "a sent email keeps no link"
    );

    // A failure is put off, and given up after six tries.
    sqlx::query(
        "INSERT INTO emails (to_address, subject, body) VALUES ('x@example.com', 's', 'b')",
    )
    .execute(&db)
    .await
    .unwrap();
    for tries in 0..7 {
        let kept = "SELECT count(*) FROM emails WHERE body <> ''";
        assert_eq!(count(&db, kept).await, i64::from(tries < 6), "{tries}");
        send_due(&db, |_| async { Err("refused".to_owned()) })
            .await
            .unwrap();
        sqlx::query("UPDATE emails SET send_after = now()")
            .execute(&db)
            .await
            .unwrap();
    }
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM emails WHERE failed_at IS NOT NULL AND attempts = 6"
        )
        .await,
        1
    );
}

#[sqlx::test]
async fn private_data_saved_twice_at_once_loses_nothing(db: PgPool) {
    let app = app(&db);
    set_up_company(&db).await;
    let hr = user(&db, "hr@example.com", false, true).await;
    let own = user(&db, "nour@example.com", false, false).await;
    let id = employee(&db, "Nour Adel", Some(own), None).await;
    let (hr, own) = (session(&db, hr).await, session(&db, own).await);
    let path = format!("/api/employees/{id}/private");
    let before = json!({ "phone": "0100", "bank_account": "OLD-ACCOUNT" });
    let saved = ask(&app, &hr, "PUT", &path, Some(before)).await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);

    // Both read the same record; then HR changes the account while the person changes the phone.
    let mut bank = saved.body.clone();
    bank["bank_account"] = "NEW-ACCOUNT".into();
    let mut phone = saved.body;
    phone["phone"] = "0111".into();
    let (one, two) = tokio::join!(
        ask(&app, &hr, "PUT", &path, Some(bank)),
        ask(&app, &own, "PUT", &path, Some(phone)),
    );
    let hr_won = one.status == StatusCode::OK;
    let (won, lost) = if hr_won { (one, two) } else { (two, one) };
    assert_eq!(won.status, StatusCode::OK, "{}", won.text);
    assert_eq!(lost.status, StatusCode::CONFLICT, "{}", lost.text);
    assert_eq!(lost.body["error"]["code"], "changed_meanwhile");

    // The refused one reads again and saves: both changes are there.
    let (who, field, value) = if hr_won {
        (&own, "phone", "0111")
    } else {
        (&hr, "bank_account", "NEW-ACCOUNT")
    };
    let mut again = ask(&app, who, "GET", &path, None).await.body;
    again[field] = value.into();
    assert_eq!(
        ask(&app, who, "PUT", &path, Some(again)).await.status,
        StatusCode::OK
    );
    let end = ask(&app, &hr, "GET", &path, None).await.body;
    assert_eq!(
        (&end["phone"], &end["bank_account"]),
        (&json!("0111"), &json!("NEW-ACCOUNT"))
    );
}
