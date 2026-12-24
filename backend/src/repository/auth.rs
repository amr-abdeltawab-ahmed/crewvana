use sqlx::PgConnection;
use uuid::Uuid;

use crate::{
    model::{
        Locale,
        auth::{Access, Account, Link, Me, Purpose, Setup},
    },
    service::access::Viewer,
};

type Result<T> = sqlx::Result<T>;

pub async fn company_exists(db: &mut PgConnection) -> Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM company)")
        .fetch_one(db)
        .await
}

/// Held until the transaction ends, so that two first visitors cannot both set up.
pub async fn lock_setup(db: &mut PgConnection) -> Result<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('setup'))")
        .execute(db)
        .await?;
    Ok(())
}

pub async fn time_zone_exists(db: &mut PgConnection, name: &str) -> Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_timezone_names WHERE name = $1)")
        .bind(name)
        .fetch_one(db)
        .await
}

pub async fn insert_company(db: &mut PgConnection, input: &Setup, locale: Locale) -> Result<()> {
    sqlx::query(
        "INSERT INTO company (id, name, time_zone, currency, currency_decimals, work_days, default_locale, first_leave_year)
         VALUES (1, $1, $2, $3, $4, $5, $6, extract(year FROM now() AT TIME ZONE $2))",
    )
    .bind(&input.company_name)
    .bind(&input.time_zone)
    .bind(&input.currency)
    .bind(input.currency_decimals)
    .bind(&input.work_days)
    .bind(locale)
    .execute(db)
    .await?;
    Ok(())
}

/// The first account: admin and HR.
pub async fn insert_owner(
    db: &mut PgConnection,
    email: &str,
    password_hash: &str,
    locale: Locale,
) -> Result<Uuid> {
    sqlx::query_scalar(
        "INSERT INTO users (email, password_hash, is_admin, is_hr, locale)
         VALUES ($1, $2, true, true, $3) RETURNING id",
    )
    .bind(email)
    .bind(password_hash)
    .bind(locale)
    .fetch_one(db)
    .await
}

pub async fn password_hash(db: &mut PgConnection, email: &str) -> Result<Option<(Uuid, String)>> {
    sqlx::query_as(
        "SELECT id, password_hash FROM live_accounts
         WHERE email = $1 AND password_hash IS NOT NULL",
    )
    .bind(email)
    .fetch_optional(db)
    .await
}

pub async fn insert_session(db: &mut PgConnection, token_hash: &[u8], user: Uuid) -> Result<()> {
    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, expires_at) VALUES ($1, $2, now() + interval '14 days')",
    )
    .bind(token_hash)
    .bind(user)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn session_viewer(db: &mut PgConnection, token_hash: &[u8]) -> Result<Option<Viewer>> {
    sqlx::query_as(
        "SELECT u.id AS user_id, u.is_admin, u.is_hr, e.id AS employee_id,
                NOT EXISTS (SELECT 1 FROM live_accounts o WHERE o.is_hr AND o.id <> u.id
                            AND o.password_hash IS NOT NULL) AS sole_hr
         FROM sessions s JOIN live_accounts u ON u.id = s.user_id LEFT JOIN employees e ON e.user_id = u.id
         WHERE s.token_hash = $1 AND s.expires_at > now()",
    )
    .bind(token_hash)
    .fetch_optional(db)
    .await
}

pub async fn delete_session(db: &mut PgConnection, token_hash: &[u8]) -> Result<()> {
    sqlx::query("DELETE FROM sessions WHERE token_hash = $1")
        .bind(token_hash)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn me(db: &mut PgConnection, user: Uuid) -> Result<Me> {
    sqlx::query_as(
        "SELECT u.email, u.locale, u.is_admin, u.is_hr, e.id AS employee_id, c.name, c.time_zone,
                c.currency, c.currency_decimals, c.work_days,
                to_char(now() AT TIME ZONE c.time_zone, 'YYYY-MM-DD') AS today
         FROM users u CROSS JOIN company c LEFT JOIN employees e ON e.user_id = u.id
         WHERE u.id = $1",
    )
    .bind(user)
    .fetch_one(db)
    .await
}

pub async fn set_locale(db: &mut PgConnection, user: Uuid, locale: Locale) -> Result<()> {
    sqlx::query("UPDATE users SET locale = $2 WHERE id = $1")
        .bind(user)
        .bind(locale)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn delete_sessions(db: &mut PgConnection, user: Uuid) -> Result<()> {
    sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(user)
        .execute(db)
        .await?;
    Ok(())
}

/// The sweep of the worker.
pub async fn delete_expired(db: &mut PgConnection) -> Result<()> {
    sqlx::query("DELETE FROM sessions WHERE expires_at <= now()")
        .execute(&mut *db)
        .await?;
    sqlx::query("DELETE FROM tokens WHERE expires_at <= now()")
        .execute(db)
        .await?;
    Ok(())
}

pub async fn insert_token(
    db: &mut PgConnection,
    token_hash: &[u8],
    user: Uuid,
    purpose: Purpose,
    hours: i32,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO tokens (token_hash, user_id, purpose, expires_at)
         VALUES ($1, $2, $3, now() + make_interval(hours => $4))",
    )
    .bind(token_hash)
    .bind(user)
    .bind(purpose)
    .bind(hours)
    .execute(db)
    .await?;
    Ok(())
}

/// Unused links only: a used one is kept until it expires.
pub async fn delete_tokens(db: &mut PgConnection, user: Uuid) -> Result<()> {
    sqlx::query("DELETE FROM tokens WHERE user_id = $1 AND used_at IS NULL")
        .bind(user)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn link(db: &mut PgConnection, token_hash: &[u8]) -> Result<Option<Link>> {
    sqlx::query_as(
        "SELECT t.purpose, u.email FROM tokens t JOIN live_accounts u ON u.id = t.user_id
         WHERE t.token_hash = $1 AND t.used_at IS NULL AND t.expires_at > now()",
    )
    .bind(token_hash)
    .fetch_optional(db)
    .await
}

pub async fn use_token(db: &mut PgConnection, token_hash: &[u8]) -> Result<Option<Uuid>> {
    sqlx::query_scalar(
        "UPDATE tokens t SET used_at = now() FROM live_accounts u
         WHERE t.token_hash = $1 AND t.used_at IS NULL AND t.expires_at > now()
           AND u.id = t.user_id
         RETURNING t.user_id",
    )
    .bind(token_hash)
    .fetch_optional(db)
    .await
}

pub async fn password_of(db: &mut PgConnection, user: Uuid) -> Result<Option<String>> {
    sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(user)
        .fetch_one(db)
        .await
}

pub async fn set_password(db: &mut PgConnection, user: Uuid, hash: &str) -> Result<()> {
    sqlx::query("UPDATE users SET password_hash = $2 WHERE id = $1")
        .bind(user)
        .bind(hash)
        .execute(db)
        .await?;
    Ok(())
}

/// An active account that can be sent a reset link.
pub async fn resettable(db: &mut PgConnection, email: &str) -> Result<Option<(Uuid, Locale)>> {
    sqlx::query_as(
        "SELECT id, locale FROM live_accounts
         WHERE email = $1 AND password_hash IS NOT NULL",
    )
    .bind(email)
    .fetch_optional(db)
    .await
}

#[derive(sqlx::FromRow)]
pub struct CompanyBrief {
    pub name: String,
    pub default_locale: Locale,
}

pub async fn company_brief(db: &mut PgConnection) -> Result<CompanyBrief> {
    sqlx::query_as("SELECT name, default_locale FROM company")
        .fetch_one(db)
        .await
}

pub async fn insert_invited(db: &mut PgConnection, email: &str, locale: Locale) -> Result<Uuid> {
    sqlx::query_scalar("INSERT INTO users (email, locale) VALUES ($1, $2) RETURNING id")
        .bind(email)
        .bind(locale)
        .fetch_one(db)
        .await
}

pub async fn set_email(db: &mut PgConnection, user: Uuid, email: &str) -> Result<()> {
    sqlx::query("UPDATE users SET email = $2 WHERE id = $1")
        .bind(user)
        .bind(email)
        .execute(db)
        .await?;
    Ok(())
}

macro_rules! account {
    ($tail:literal) => {
        concat!(
            "SELECT u.id, u.email, e.full_name AS name, u.is_admin, u.is_hr,
                    CASE WHEN u.disabled_at IS NOT NULL THEN 'disabled'
                         WHEN u.password_hash IS NULL THEN 'invited' ELSE 'active' END AS status
             FROM users u LEFT JOIN employees e ON e.user_id = u.id ",
            $tail
        )
    };
}

pub async fn account(db: &mut PgConnection, user: Uuid) -> Result<Account> {
    sqlx::query_as(account!("WHERE u.id = $1"))
        .bind(user)
        .fetch_one(db)
        .await
}

pub async fn account_by_email(db: &mut PgConnection, email: &str) -> Result<Option<Account>> {
    sqlx::query_as(account!("WHERE u.email = $1"))
        .bind(email)
        .fetch_optional(db)
        .await
}

pub async fn lock_account(db: &mut PgConnection, user: Uuid) -> Result<Option<Account>> {
    sqlx::query_as(account!("WHERE u.id = $1 FOR UPDATE OF u"))
        .bind(user)
        .fetch_optional(db)
        .await
}

pub async fn accounts(
    db: &mut PgConnection,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<Account>> {
    sqlx::query_as(account!(
        "WHERE $1::uuid IS NULL OR u.email > (SELECT email FROM users WHERE id = $1)
         ORDER BY u.email LIMIT $2"
    ))
    .bind(after)
    .bind(limit)
    .fetch_all(db)
    .await
}

/// Held until the transaction ends.
pub async fn lock_admins(db: &mut PgConnection) -> Result<()> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('admins'))")
        .execute(db)
        .await?;
    Ok(())
}

pub async fn is_active_admin(db: &mut PgConnection, user: Uuid) -> Result<bool> {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM live_accounts WHERE id = $1 AND is_admin)")
        .bind(user)
        .fetch_one(db)
        .await
}

pub async fn set_access(db: &mut PgConnection, user: Uuid, access: &Access) -> Result<()> {
    sqlx::query(
        "UPDATE users SET is_admin = $2, is_hr = $3,
                disabled_at = CASE WHEN $4 THEN coalesce(disabled_at, now()) END
         WHERE id = $1",
    )
    .bind(user)
    .bind(access.is_admin)
    .bind(access.is_hr)
    .bind(access.disabled)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn employee_of(db: &mut PgConnection, user: Uuid) -> Result<Option<Uuid>> {
    sqlx::query_scalar("SELECT id FROM employees WHERE user_id = $1")
        .bind(user)
        .fetch_optional(db)
        .await
}

pub async fn hr_addresses(db: &mut PgConnection) -> Result<Vec<(Uuid, String, Locale)>> {
    sqlx::query_as(
        "SELECT id, email, locale FROM live_accounts
         WHERE is_hr AND password_hash IS NOT NULL",
    )
    .fetch_all(db)
    .await
}
