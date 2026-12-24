use sqlx::PgConnection;
use uuid::Uuid;

use crate::model::events::{AuditEntry, Email, Notification};

type Result<T> = sqlx::Result<T>;

pub async fn insert_audit(
    db: &mut PgConnection,
    actor: Uuid,
    action: &str,
    employee: Option<Uuid>,
    entity_id: Option<Uuid>,
    fields: &[&str],
) -> Result<()> {
    sqlx::query(
        "INSERT INTO audit_log (actor_user_id, action, employee_id, entity, entity_id, fields)
         VALUES ($1, $2, $3, split_part($2, '.', 1), $4, $5)",
    )
    .bind(actor)
    .bind(action)
    .bind(employee)
    .bind(entity_id)
    .bind(fields)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn audit(
    db: &mut PgConnection,
    before: Option<i64>,
    limit: i64,
) -> Result<Vec<AuditEntry>> {
    sqlx::query_as(
        r#"SELECT a.id, to_char(a.at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS at,
                  u.email AS actor, a.action, a.employee_id, e.full_name AS employee, a.fields
           FROM audit_log a
           LEFT JOIN users u ON u.id = a.actor_user_id
           LEFT JOIN employees e ON e.id = a.employee_id
           WHERE $1::bigint IS NULL OR a.id < $1
           ORDER BY a.id DESC LIMIT $2"#,
    )
    .bind(before)
    .bind(limit)
    .fetch_all(db)
    .await
}

pub async fn insert_notification(
    db: &mut PgConnection,
    user: Uuid,
    kind: &str,
    values: &[(&str, &str)],
    link: &str,
) -> Result<()> {
    let (names, values): (Vec<&str>, Vec<&str>) = values.iter().copied().unzip();
    sqlx::query(
        "INSERT INTO notifications (user_id, kind, params, link)
         VALUES ($1, $2, jsonb_object($3::text[], $4::text[]), $5)",
    )
    .bind(user)
    .bind(kind)
    .bind(names)
    .bind(values)
    .bind(link)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn notifications(db: &mut PgConnection, user: Uuid) -> Result<Vec<Notification>> {
    sqlx::query_as(
        r#"SELECT id, kind, link, params->>'name' AS name, params->>'start' AS start,
                  params->>'end' AS "end", params->>'email' AS email,
                  params->>'month' AS month, read_at IS NOT NULL AS read,
                  to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS at
           FROM notifications WHERE user_id = $1 ORDER BY id DESC LIMIT 50"#,
    )
    .bind(user)
    .fetch_all(db)
    .await
}

pub async fn unread(db: &mut PgConnection, user: Uuid) -> Result<i64> {
    sqlx::query_scalar("SELECT count(*) FROM notifications WHERE user_id = $1 AND read_at IS NULL")
        .bind(user)
        .fetch_one(db)
        .await
}

pub async fn has_notification(db: &mut PgConnection, user: Uuid, id: Uuid) -> Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM notifications WHERE user_id = $1 AND id = $2)")
        .bind(user)
        .bind(id)
        .fetch_one(db)
        .await
}

pub async fn mark_read(db: &mut PgConnection, user: Uuid, id: Uuid, older: bool) -> Result<()> {
    sqlx::query(
        "UPDATE notifications SET read_at = now()
         WHERE user_id = $1 AND read_at IS NULL AND (id = $2 OR ($3 AND id < $2))",
    )
    .bind(user)
    .bind(id)
    .bind(older)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn delete_old_notifications(db: &mut PgConnection) -> Result<()> {
    sqlx::query("DELETE FROM notifications WHERE created_at < now() - interval '90 days'")
        .execute(db)
        .await?;
    Ok(())
}

pub async fn insert_email(
    db: &mut PgConnection,
    to: &str,
    subject: &str,
    body: &str,
) -> Result<()> {
    sqlx::query("INSERT INTO emails (to_address, subject, body) VALUES ($1, $2, $3)")
        .bind(to)
        .bind(subject)
        .bind(body)
        .execute(db)
        .await?;
    Ok(())
}

/// The next email to send, locked. Other workers pass over it.
pub async fn next_email(db: &mut PgConnection) -> Result<Option<Email>> {
    sqlx::query_as(
        "SELECT id, to_address, subject, body, attempts FROM emails
         WHERE sent_at IS NULL AND failed_at IS NULL AND send_after <= now()
         ORDER BY send_after, id FOR UPDATE SKIP LOCKED LIMIT 1",
    )
    .fetch_optional(db)
    .await
}

/// The body goes with the last attempt: it can hold a link that still works.
pub async fn email_sent(db: &mut PgConnection, id: Uuid) -> Result<()> {
    sqlx::query(
        "UPDATE emails SET sent_at = now(), attempts = attempts + 1, body = '' WHERE id = $1",
    )
    .bind(id)
    .execute(db)
    .await?;
    Ok(())
}

/// Tries again after 1, 2, 4, 8 and 16 minutes, then gives up.
pub async fn email_failed(db: &mut PgConnection, id: Uuid, error: &str) -> Result<()> {
    sqlx::query(
        "UPDATE emails SET attempts = attempts + 1, last_error = $2,
                send_after = now() + make_interval(mins => power(2, attempts)::int),
                failed_at = CASE WHEN attempts + 1 >= 6 THEN now() END,
                body = CASE WHEN attempts + 1 >= 6 THEN '' ELSE body END
         WHERE id = $1",
    )
    .bind(id)
    .bind(error)
    .execute(db)
    .await?;
    Ok(())
}
