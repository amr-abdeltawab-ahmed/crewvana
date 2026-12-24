//! Leaving and erasure. The service holds the company row alone while these run.

use sqlx::PgConnection;
use time::Date;
use uuid::Uuid;

use crate::service::access::Grant;

type Result<T> = sqlx::Result<T>;

#[derive(sqlx::FromRow)]
pub struct Leaver {
    pub number: i32,
    pub full_name: String,
    pub work_email: Option<String>,
    pub user_id: Option<Uuid>,
    pub hire_date: Date,
    pub last_day: Option<Date>,
}

pub async fn leaver(db: &mut PgConnection, grant: &Grant) -> Result<Leaver> {
    sqlx::query_as(
        "SELECT number, full_name, work_email, user_id, hire_date, last_day
         FROM employees WHERE id = $1 FOR UPDATE",
    )
    .bind(grant.employee())
    .fetch_one(db)
    .await
}

/// Whether an admin, and an HR, remain without `user`: (for an admin, for HR). True for a
/// right that `user` does not hold. Whoever has a last day does not count, however far off.
pub async fn others_stay(db: &mut PgConnection, user: Uuid) -> Result<(bool, bool)> {
    sqlx::query_as(
        "WITH staying AS (
             SELECT is_admin, is_hr FROM live_accounts a
             WHERE a.id <> $1 AND a.password_hash IS NOT NULL AND NOT EXISTS (
                 SELECT 1 FROM employees e WHERE e.user_id = a.id AND e.last_day IS NOT NULL))
         SELECT NOT is_admin OR EXISTS (SELECT 1 FROM staying WHERE is_admin),
                NOT is_hr OR EXISTS (SELECT 1 FROM staying WHERE is_hr)
         FROM users WHERE id = $1",
    )
    .bind(user)
    .fetch_one(db)
    .await
}

pub async fn set_last_day(db: &mut PgConnection, grant: &Grant, day: Option<Date>) -> Result<()> {
    sqlx::query("UPDATE employees SET last_day = $2 WHERE id = $1")
        .bind(grant.employee())
        .bind(day)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn has_reports(db: &mut PgConnection, grant: &Grant, today: Date) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM employees
                        WHERE manager_id = $1 AND (last_day IS NULL OR last_day >= $2))",
    )
    .bind(grant.employee())
    .bind(today)
    .fetch_one(db)
    .await
}

/// Gives the reports to `to`, as job changes of today. If `to` is one of them, they move up to
/// the leaver's manager. Returns (change, employee) of each.
pub async fn move_reports(
    db: &mut PgConnection,
    grant: &Grant,
    to: Uuid,
    today: Date,
    by: Uuid,
) -> Result<Vec<(Uuid, Uuid)>> {
    sqlx::query_as(
        "WITH moved AS (
             UPDATE employees SET manager_id = CASE WHEN id = $2
                 THEN (SELECT manager_id FROM employees WHERE id = $1) ELSE $2 END
             WHERE manager_id = $1 AND (last_day IS NULL OR last_day >= $3)
             RETURNING id, department_id, position_id, manager_id, hire_date)
         INSERT INTO job_changes
             (employee_id, effective_on, department_id, position_id, manager_id, recorded_by)
         SELECT id, greatest($3, hire_date), department_id, position_id, manager_id, $4 FROM moved
         RETURNING id, employee_id",
    )
    .bind(grant.employee())
    .bind(to)
    .bind(today)
    .bind(by)
    .fetch_all(db)
    .await
}

pub async fn disable(db: &mut PgConnection, user: Uuid) -> Result<()> {
    sqlx::query("UPDATE users SET disabled_at = coalesce(disabled_at, now()) WHERE id = $1")
        .bind(user)
        .execute(db)
        .await?;
    Ok(())
}

/// Clears the personal data. The account takes its sessions, links and notifications with
/// it. Contracts, job history, leave dates, payslips and the audit log stay.
pub async fn erase(db: &mut PgConnection, grant: &Grant, person: &Leaver) -> Result<()> {
    let id = grant.employee();
    let addresses: Vec<String> = sqlx::query_scalar(
        "SELECT lower(address) FROM (
             SELECT email FROM users WHERE id = $1
             UNION SELECT $2
             UNION SELECT personal_email FROM employee_private WHERE employee_id = $3) a(address)
         WHERE address IS NOT NULL",
    )
    .bind(person.user_id)
    .bind(&person.work_email)
    .bind(id)
    .fetch_all(&mut *db)
    .await?;
    sqlx::query("DELETE FROM emails WHERE lower(to_address) = ANY($1)")
        .bind(&addresses)
        .execute(&mut *db)
        .await?;
    // Others were told things that name this person.
    sqlx::query(
        "DELETE FROM notifications WHERE params->>'name' = $1 OR params->>'email' = ANY($2)",
    )
    .bind(&person.full_name)
    .bind(&addresses)
    .execute(&mut *db)
    .await?;
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(person.user_id)
        .execute(&mut *db)
        .await?;
    // The record is marked before the job notes, which may only be emptied after it.
    for statement in [
        "UPDATE employees SET full_name = 'Former employee #' || number, work_email = NULL,
                erased_at = now() WHERE id = $1",
        "DELETE FROM employee_private WHERE employee_id = $1",
        "DELETE FROM documents WHERE employee_id = $1",
        "UPDATE leave_requests SET private_note = NULL, decision_note = NULL WHERE employee_id = $1",
        "UPDATE leave_adjustments SET reason = '-' WHERE employee_id = $1",
        "UPDATE job_changes SET note = NULL WHERE employee_id = $1 AND note IS NOT NULL",
    ] {
        sqlx::query(statement).bind(id).execute(&mut *db).await?;
    }
    Ok(())
}
