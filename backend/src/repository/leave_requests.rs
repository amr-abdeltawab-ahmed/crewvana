//! Leave requests, and who is around to decide them.

use sqlx::PgConnection;
use time::Date;
use uuid::Uuid;

use crate::{
    model::{Locale, leave_requests::*},
    service::{access::Grant, leave_rules::Span},
};

type Result<T> = sqlx::Result<T>;

/// The actor's rights as they are now, held until the transaction ends: (admin, HR).
pub async fn lock_actor(db: &mut PgConnection, user: Uuid) -> Result<Option<(bool, bool)>> {
    sqlx::query_as("SELECT is_admin, is_hr FROM live_accounts WHERE id = $1 FOR SHARE")
        .bind(user)
        .fetch_optional(db)
        .await
}

#[derive(sqlx::FromRow)]
pub struct Requester {
    pub full_name: String,
    pub hire_date: Date,
    pub last_day: Option<Date>,
    /// Of an account that can sign in.
    pub user_id: Option<Uuid>,
    pub email: Option<String>,
    pub locale: Option<Locale>,
}

/// Locks the record: leave writes about one person take turns, and their manager stays.
pub async fn lock_requester(db: &mut PgConnection, employee: Uuid) -> Result<Option<Requester>> {
    sqlx::query_as(
        "SELECT e.full_name, e.hire_date, e.last_day, u.id AS user_id, u.email, u.locale
         FROM employees e
         LEFT JOIN live_accounts u ON u.id = e.user_id AND u.password_hash IS NOT NULL
         WHERE e.id = $1 FOR NO KEY UPDATE OF e",
    )
    .bind(employee)
    .fetch_optional(db)
    .await
}

/// An account that could have a say: HR, an admin or someone up the reporting line.
#[derive(sqlx::FromRow)]
pub struct Person {
    pub user_id: Uuid,
    pub email: String,
    pub locale: Locale,
    pub is_hr: bool,
    pub is_admin: bool,
    /// 1 is the direct manager.
    pub depth: Option<i32>,
    /// On approved leave for all of today.
    pub away: bool,
}

/// Accounts that can sign in, never the requester's.
pub async fn people(db: &mut PgConnection, requester: Uuid) -> Result<Vec<Person>> {
    sqlx::query_as(
        "WITH RECURSIVE line(id, depth) AS (
             SELECT manager_id, 1 FROM employees WHERE id = $1
             UNION ALL
             SELECT e.manager_id, line.depth + 1 FROM line JOIN employees e ON e.id = line.id
         ) CYCLE id SET looped USING path
         SELECT u.id AS user_id, u.email, u.locale, u.is_hr, u.is_admin, l.depth,
                EXISTS (SELECT 1 FROM leave_requests r
                        WHERE r.employee_id = e.id AND r.status = 'approved' AND r.slots @>
                            int4range((c.today - DATE '2000-01-01') * 2,
                                      (c.today - DATE '2000-01-01') * 2 + 2)) AS away
         FROM live_accounts u
         CROSS JOIN (SELECT (now() AT TIME ZONE time_zone)::date AS today FROM company) c
         LEFT JOIN employees e ON e.user_id = u.id
         LEFT JOIN line l ON l.id = e.id AND NOT l.looped
         WHERE u.password_hash IS NOT NULL AND e.id IS DISTINCT FROM $1
           AND (u.is_hr OR u.is_admin OR l.id IS NOT NULL)",
    )
    .bind(requester)
    .fetch_all(db)
    .await
}

macro_rules! requests {
    ($tail:literal) => {
        concat!(
            "SELECT r.id, r.employee_id, e.full_name AS employee, r.leave_type_id,
                    t.name AS leave_type, t.name_ar AS leave_type_ar,
                    r.start_date::text AS start_date, r.end_date::text AS end_date,
                    r.starts_midday, r.ends_midday, r.half_days, r.status, r.private_note,
                    r.decision_note, r.leave_type_id AS kind, t.tracks_balance, t.confidential,
                    r.start_date AS first_day, r.decided_by
             FROM leave_requests r
             JOIN employees e ON e.id = r.employee_id
             JOIN leave_types t ON t.id = r.leave_type_id ",
            $tail
        )
    };
}

pub async fn get(db: &mut PgConnection, id: Uuid) -> Result<Option<LeaveRequest>> {
    sqlx::query_as(requests!("WHERE r.id = $1"))
        .bind(id)
        .fetch_optional(db)
        .await
}

pub async fn owner(db: &mut PgConnection, id: Uuid) -> Result<Option<Uuid>> {
    sqlx::query_scalar("SELECT employee_id FROM leave_requests WHERE id = $1")
        .bind(id)
        .fetch_optional(db)
        .await
}

pub async fn history(
    db: &mut PgConnection,
    grant: &Grant,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<LeaveRequest>> {
    sqlx::query_as(requests!(
        "WHERE r.employee_id = $1 AND ($2::uuid IS NULL OR r.id < $2) ORDER BY r.id DESC LIMIT $3"
    ))
    .bind(grant.employee())
    .bind(after)
    .bind(limit)
    .fetch_all(db)
    .await
}

/// Everyone's; the service keeps what the viewer may decide.
pub async fn pending(db: &mut PgConnection) -> Result<Vec<LeaveRequest>> {
    sqlx::query_as(requests!(
        "WHERE r.status = 'pending' ORDER BY r.start_date, r.id"
    ))
    .fetch_all(db)
    .await
}

/// (start, cost) of the pending and approved requests of one balance year.
pub async fn booked(
    db: &mut PgConnection,
    grant: &Grant,
    kind: Uuid,
    year: i32,
) -> Result<Vec<(Date, i32)>> {
    sqlx::query_as(
        "SELECT start_date, half_days FROM leave_requests
         WHERE employee_id = $1 AND leave_type_id = $2 AND extract(year FROM start_date) = $3
           AND status IN ('pending', 'approved')",
    )
    .bind(grant.employee())
    .bind(kind)
    .bind(year)
    .fetch_all(db)
    .await
}

pub struct New<'a> {
    pub kind: Uuid,
    pub span: Span,
    pub half_days: i32,
    pub work_days: &'a [i16],
    /// Recorded as approved by whoever files it.
    pub approved: bool,
    pub note: Option<&'a str>,
    pub by: Uuid,
}

pub async fn insert(db: &mut PgConnection, grant: &Grant, new: &New<'_>) -> Result<Uuid> {
    sqlx::query_scalar(
        "INSERT INTO leave_requests
            (employee_id, leave_type_id, start_date, end_date, starts_midday, ends_midday,
             half_days, work_days, status, private_note, created_by, decided_by, decided_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, CASE WHEN $9 THEN 'approved' ELSE 'pending' END,
             $10, $11, CASE WHEN $9 THEN $11 END, CASE WHEN $9 THEN now() END)
         RETURNING id",
    )
    .bind(grant.employee())
    .bind(new.kind)
    .bind(new.span.start)
    .bind(new.span.end)
    .bind(new.span.starts_midday)
    .bind(new.span.ends_midday)
    .bind(new.half_days)
    .bind(new.work_days)
    .bind(new.approved)
    .bind(new.note)
    .bind(new.by)
    .fetch_one(db)
    .await
}

/// `false` if the status is no longer `from`. A cancellation keeps who had decided.
pub async fn set_status(
    db: &mut PgConnection,
    id: Uuid,
    from: &str,
    to: &str,
    note: Option<&str>,
    by: Uuid,
) -> Result<bool> {
    let done = sqlx::query(
        "UPDATE leave_requests SET status = $3,
                decision_note = CASE WHEN $3 = 'cancelled' THEN decision_note ELSE $4 END,
                decided_by = CASE WHEN $3 = 'cancelled' THEN decided_by ELSE $5 END,
                decided_at = CASE WHEN $3 = 'cancelled' THEN decided_at ELSE now() END
         WHERE id = $1 AND status = $2",
    )
    .bind(id)
    .bind(from)
    .bind(to)
    .bind(note)
    .bind(by)
    .execute(db)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// HR sees everyone. Others see themselves and their reports, and of their department only
/// who is away on approved leave.
pub async fn calendar(
    db: &mut PgConnection,
    from: Date,
    to: Date,
    viewer: Option<Uuid>,
    is_hr: bool,
) -> Result<Vec<Away>> {
    sqlx::query_as(
        "SELECT r.employee_id, e.full_name AS employee, r.start_date::text AS start_date,
                r.end_date::text AS end_date, r.starts_midday, r.ends_midday, r.status,
                t.id AS leave_type_id, t.name AS leave_type, t.name_ar AS leave_type_ar
         FROM leave_requests r
         JOIN employees e ON e.id = r.employee_id
         LEFT JOIN employees me ON me.id = $3
         LEFT JOIN leave_types t ON t.id = r.leave_type_id
              AND ($4 OR e.id = $3 OR (e.manager_id = $3 AND NOT t.confidential) IS TRUE)
         WHERE r.start_date <= $2 AND r.end_date >= $1 AND r.status IN ('pending', 'approved')
           AND ($4 OR e.id = $3 OR e.manager_id = $3
                OR (r.status = 'approved' AND e.department_id = me.department_id))
         ORDER BY r.start_date, e.full_name, r.id",
    )
    .bind(from)
    .bind(to)
    .bind(viewer)
    .bind(is_hr)
    .fetch_all(db)
    .await
}
