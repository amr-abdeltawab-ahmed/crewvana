//! Documents are reached with a `Grant`. Without `all`, only what the person may see of their own.

use sqlx::PgConnection;
use uuid::Uuid;

use crate::{model::documents::*, service::access::Grant};

type Result<T> = sqlx::Result<T>;

/// What an `EmployeeDocument` is read from.
macro_rules! columns {
    () => {
        r#"id, category, name, content_type, size, shared, leave_request_id,
           to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS created_at"#
    };
}

pub async fn list(
    db: &mut PgConnection,
    grant: &Grant,
    all: bool,
) -> Result<Vec<EmployeeDocument>> {
    sqlx::query_as(concat!(
        "SELECT ",
        columns!(),
        " FROM documents WHERE employee_id = $1 AND ($2 OR shared OR category = 'medical')
         ORDER BY id DESC",
    ))
    .bind(grant.employee())
    .bind(all)
    .fetch_all(db)
    .await
}

pub async fn get(
    db: &mut PgConnection,
    grant: &Grant,
    id: Uuid,
    all: bool,
) -> Result<Option<EmployeeDocument>> {
    sqlx::query_as(concat!(
        "SELECT ",
        columns!(),
        " FROM documents
         WHERE id = $2 AND employee_id = $1 AND ($3 OR shared OR category = 'medical')",
    ))
    .bind(grant.employee())
    .bind(id)
    .bind(all)
    .fetch_optional(db)
    .await
}

pub async fn owner(db: &mut PgConnection, id: Uuid) -> Result<Option<Uuid>> {
    sqlx::query_scalar("SELECT employee_id FROM documents WHERE id = $1")
        .bind(id)
        .fetch_optional(db)
        .await
}

pub async fn content(db: &mut PgConnection, grant: &Grant, id: Uuid) -> Result<Option<Vec<u8>>> {
    sqlx::query_scalar("SELECT content FROM documents WHERE id = $2 AND employee_id = $1")
        .bind(grant.employee())
        .bind(id)
        .fetch_optional(db)
        .await
}

/// How many the person has. Holds their record, so that uploads take turns.
pub async fn lock_and_count(db: &mut PgConnection, grant: &Grant) -> Result<i64> {
    sqlx::query("SELECT 1 FROM employees WHERE id = $1 FOR NO KEY UPDATE")
        .bind(grant.employee())
        .execute(&mut *db)
        .await?;
    sqlx::query_scalar("SELECT count(*) FROM documents WHERE employee_id = $1")
        .bind(grant.employee())
        .fetch_one(db)
        .await
}

pub async fn insert(
    db: &mut PgConnection,
    grant: &Grant,
    input: &NewDocument,
    content_type: &str,
    content: &[u8],
    by: Uuid,
) -> Result<EmployeeDocument> {
    sqlx::query_as(concat!(
        "INSERT INTO documents
            (employee_id, category, name, content_type, size, content, shared, uploaded_by,
             leave_request_id)
         VALUES ($1, $2, $3, $4, octet_length($5), $5, $6, $7, $8) RETURNING ",
        columns!(),
    ))
    .bind(grant.employee())
    .bind(&input.category)
    .bind(&input.name)
    .bind(content_type)
    .bind(content)
    .bind(input.shared)
    .bind(by)
    .bind(input.leave_request_id)
    .fetch_one(db)
    .await
}

/// Whether it was still there.
pub async fn delete(db: &mut PgConnection, grant: &Grant, id: Uuid) -> Result<bool> {
    let done = sqlx::query("DELETE FROM documents WHERE id = $2 AND employee_id = $1")
        .bind(grant.employee())
        .bind(id)
        .execute(db)
        .await?;
    Ok(done.rows_affected() > 0)
}
