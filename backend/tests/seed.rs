mod common;

use common::{PASSWORD, count};
use crewvana::{
    Config,
    service::{Error, secrets::Key, seed},
};
use sqlx::PgPool;

fn config() -> Config {
    Config {
        url: "http://crewvana.test".into(),
        trust_proxy: false,
        mail: true,
        key: Key::from_hex(&"ab".repeat(32)).unwrap(),
    }
}

#[sqlx::test]
async fn fills_an_empty_database_all_or_nothing(db: PgPool) {
    // A step in the middle fails: nothing before it stays.
    sqlx::query("INSERT INTO departments (name) VALUES ('design')")
        .execute(&db)
        .await
        .unwrap();
    assert!(seed::run(&db, config(), PASSWORD).await.is_err());
    let left = "SELECT (SELECT count(*) FROM company) + (SELECT count(*) FROM users)
                     + (SELECT count(*) FROM audit_log)";
    assert_eq!(count(&db, left).await, 0);
    sqlx::query("DELETE FROM departments")
        .execute(&db)
        .await
        .unwrap();

    seed::run(&db, config(), PASSWORD).await.unwrap();
    for (sql, expected) in [
        ("SELECT count(*) FROM employees", 18),
        ("SELECT count(*) FROM departments", 4),
        (
            "SELECT count(*) FROM payroll_runs WHERE status = 'finalized'",
            2,
        ),
        (
            "SELECT count(*) FROM payroll_runs WHERE status = 'draft'",
            1,
        ),
        (
            "SELECT count(*) FROM leave_requests WHERE status = 'approved'",
            4,
        ),
        (
            "SELECT count(*) FROM leave_requests WHERE status = 'pending'",
            2,
        ),
        // No mail to invented addresses, and nobody left signed in.
        ("SELECT count(*) FROM emails", 0),
        ("SELECT count(*) FROM sessions", 0),
    ] {
        assert_eq!(count(&db, sql).await, expected, "{sql}");
    }

    let again = seed::run(&db, config(), PASSWORD).await;
    assert!(matches!(again, Err(Error::Conflict("already_set_up"))));
    assert_eq!(count(&db, "SELECT count(*) FROM employees").await, 18);
}
