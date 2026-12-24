//! Job history, and the department, position and manager that follow from it.

use sqlx::PgConnection;
use time::Date;
use uuid::Uuid;

use crate::{model::jobs::*, service::access::Grant};

type Result<T> = sqlx::Result<T>;

/// The order of the history, newest first. The first row recorded is the state on joining and
/// stays the oldest, also when the hire date is corrected afterwards.
macro_rules! newest_first {
    () => {
        "ORDER BY j.id = (SELECT id FROM job_changes WHERE employee_id = $1 ORDER BY id LIMIT 1),
                  j.effective_on DESC, j.id DESC"
    };
}

pub async fn history(db: &mut PgConnection, grant: &Grant) -> Result<Vec<JobChange>> {
    sqlx::query_as(concat!(
        "SELECT j.id, j.effective_on::text AS effective_on,
                j.department_id, d.name AS department, d.name_ar AS department_ar,
                j.position_id, p.title AS position, p.title_ar AS position_ar,
                j.manager_id, m.full_name AS manager, j.note, u.email AS recorded_by
         FROM job_changes j
         LEFT JOIN departments d ON d.id = j.department_id
         LEFT JOIN positions p ON p.id = j.position_id
         LEFT JOIN employees m ON m.id = j.manager_id
         LEFT JOIN users u ON u.id = j.recorded_by
         WHERE j.employee_id = $1 ",
        newest_first!()
    ))
    .bind(grant.employee())
    .fetch_all(db)
    .await
}

#[derive(sqlx::FromRow)]
pub struct Current {
    pub hire_date: Date,
    pub last_day: Option<Date>,
    /// In the company's time zone.
    pub today: Date,
    pub department_id: Option<Uuid>,
    pub position_id: Option<Uuid>,
    pub manager_id: Option<Uuid>,
}

/// Locks the record, so that two changes of one person take turns. It leaves the key free:
/// a change naming this person as manager must not wait here, or two could deadlock.
pub async fn lock(db: &mut PgConnection, grant: &Grant) -> Result<Current> {
    sqlx::query_as(
        "SELECT e.hire_date, e.last_day, (now() AT TIME ZONE c.time_zone)::date AS today,
                e.department_id, e.position_id, e.manager_id
         FROM employees e CROSS JOIN company c WHERE e.id = $1 FOR NO KEY UPDATE OF e",
    )
    .bind(grant.employee())
    .fetch_one(db)
    .await
}

/// A last day is recorded, passed or not.
pub async fn is_leaving(db: &mut PgConnection, employee: Uuid) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM employees WHERE id = $1 AND last_day IS NOT NULL)",
    )
    .bind(employee)
    .fetch_one(db)
    .await
}

/// The first row of a new employee: what they joined with.
pub async fn insert_first(db: &mut PgConnection, grant: &Grant, by: Uuid) -> Result<()> {
    sqlx::query(
        "INSERT INTO job_changes
            (employee_id, effective_on, department_id, position_id, manager_id, recorded_by)
         SELECT id, hire_date, department_id, position_id, manager_id, $2
         FROM employees WHERE id = $1",
    )
    .bind(grant.employee())
    .bind(by)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn insert(
    db: &mut PgConnection,
    grant: &Grant,
    input: &JobChangeInput,
    effective_on: Date,
    by: Uuid,
) -> Result<Uuid> {
    sqlx::query_scalar(
        "INSERT INTO job_changes
            (employee_id, effective_on, department_id, position_id, manager_id, note, recorded_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id",
    )
    .bind(grant.employee())
    .bind(effective_on)
    .bind(input.department_id)
    .bind(input.position_id)
    .bind(input.manager_id)
    .bind(&input.note)
    .bind(by)
    .fetch_one(db)
    .await
}

/// Makes the record say what the newest row of the history says.
pub async fn apply(db: &mut PgConnection, grant: &Grant) -> Result<()> {
    sqlx::query(concat!(
        "UPDATE employees SET (department_id, position_id, manager_id) =
            (SELECT j.department_id, j.position_id, j.manager_id FROM job_changes j
             WHERE j.employee_id = $1 ",
        newest_first!(),
        " LIMIT 1) WHERE id = $1",
    ))
    .bind(grant.employee())
    .execute(db)
    .await?;
    Ok(())
}
