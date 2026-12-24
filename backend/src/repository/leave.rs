//! Leave types, holidays, balances and what holidays change in requests. Balances are reached
//! with a `Grant`. Every leave write first locks the company row.

use sqlx::PgConnection;
use time::Date;
use uuid::Uuid;

use crate::{
    model::{Locale, leave::*},
    service::access::Grant,
};

type Result<T> = sqlx::Result<T>;

#[derive(sqlx::FromRow)]
pub struct Company {
    pub name: String,
    pub time_zone: String,
    pub work_days: Vec<i16>,
    pub first_leave_year: i32,
    /// In the company's time zone.
    pub today: Date,
}

macro_rules! company {
    ($lock:literal) => {
        concat!(
            "SELECT name, time_zone, work_days, first_leave_year,
                    (now() AT TIME ZONE time_zone)::date AS today
             FROM company ",
            $lock
        )
    };
}

/// Shared for writes about one person. `alone` for what changes how days are counted, so
/// that no request or balance is written meanwhile.
pub async fn lock_company(db: &mut PgConnection, alone: bool) -> Result<Company> {
    let sql = match alone {
        true => company!("FOR UPDATE"),
        false => company!("FOR SHARE"),
    };
    sqlx::query_as(sql).fetch_one(db).await
}

pub async fn update_company(db: &mut PgConnection, input: &CompanyInput) -> Result<()> {
    sqlx::query("UPDATE company SET name = $1, time_zone = $2, work_days = $3")
        .bind(&input.name)
        .bind(&input.time_zone)
        .bind(&input.work_days)
        .execute(db)
        .await?;
    Ok(())
}

macro_rules! types {
    ($tail:literal) => {
        concat!(
            "SELECT id, name, name_ar, paid, tracks_balance, confidential, annual_half_days,
                    accrual, carry_cap_half_days, archived_at IS NOT NULL AS archived
             FROM leave_types ",
            $tail
        )
    };
}

pub async fn types(db: &mut PgConnection) -> Result<Vec<LeaveType>> {
    sqlx::query_as(types!("ORDER BY lower(name), id"))
        .fetch_all(db)
        .await
}

pub async fn lock_type(db: &mut PgConnection, id: Uuid) -> Result<Option<LeaveType>> {
    sqlx::query_as(types!("WHERE id = $1 FOR UPDATE"))
        .bind(id)
        .fetch_optional(db)
        .await
}

/// Adds a type, or changes the one named.
pub async fn save_type(
    db: &mut PgConnection,
    id: Option<Uuid>,
    input: &LeaveTypeInput,
) -> Result<LeaveType> {
    sqlx::query_as(
        "INSERT INTO leave_types AS t (id, name, name_ar, paid, tracks_balance, confidential,
                annual_half_days, accrual, carry_cap_half_days, archived_at)
         VALUES (coalesce($1, uuidv7()), $2, $3, $4, $5, $6, $7, $8, $9,
                CASE WHEN $10 THEN now() END)
         ON CONFLICT (id) DO UPDATE SET name = $2, name_ar = $3, paid = $4, tracks_balance = $5,
                confidential = $6, annual_half_days = $7, accrual = $8,
                carry_cap_half_days = $9,
                archived_at = CASE WHEN $10 THEN coalesce(t.archived_at, now()) END
         RETURNING id, name, name_ar, paid, tracks_balance, confidential, annual_half_days,
                accrual, carry_cap_half_days, archived_at IS NOT NULL AS archived",
    )
    .bind(id)
    .bind(&input.name)
    .bind(&input.name_ar)
    .bind(input.paid)
    .bind(input.tracks_balance)
    .bind(input.confidential)
    .bind(input.annual_half_days)
    .bind(input.accrual)
    .bind(input.carry_cap_half_days)
    .bind(input.archived)
    .fetch_one(db)
    .await
}

pub async fn holidays(db: &mut PgConnection, year: Option<i32>) -> Result<Vec<Holiday>> {
    sqlx::query_as(
        "SELECT day::text AS day, name, name_ar FROM holidays h
         WHERE $1::int IS NULL OR extract(year FROM h.day) = $1 ORDER BY h.day",
    )
    .bind(year)
    .fetch_all(db)
    .await
}

pub async fn holiday_days(db: &mut PgConnection, from: Date, to: Date) -> Result<Vec<Date>> {
    sqlx::query_scalar("SELECT day FROM holidays WHERE day BETWEEN $1 AND $2")
        .bind(from)
        .bind(to)
        .fetch_all(db)
        .await
}

pub async fn insert_holiday(db: &mut PgConnection, day: Date, input: &Holiday) -> Result<()> {
    sqlx::query("INSERT INTO holidays (day, name, name_ar) VALUES ($1, $2, $3)")
        .bind(day)
        .bind(&input.name)
        .bind(&input.name_ar)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn delete_holiday(db: &mut PgConnection, day: Date) -> Result<bool> {
    let done = sqlx::query("DELETE FROM holidays WHERE day = $1")
        .bind(day)
        .execute(db)
        .await?;
    Ok(done.rows_affected() > 0)
}

#[derive(sqlx::FromRow)]
pub struct Employment {
    pub hire_date: Date,
    pub last_day: Option<Date>,
}

pub async fn employment(db: &mut PgConnection, grant: &Grant) -> Result<Employment> {
    sqlx::query_as("SELECT hire_date, last_day FROM employees WHERE id = $1")
        .bind(grant.employee())
        .fetch_one(db)
        .await
}

/// The amounts of one balance row that move.
#[derive(Clone, Copy, sqlx::FromRow)]
pub struct Counts {
    pub carry_cap: i32,
    pub entitled: i32,
    pub carried: i32,
    pub adjusted: i32,
    pub pending: i32,
    pub taken: i32,
}

impl Counts {
    pub fn available(&self) -> i32 {
        self.entitled + self.carried + self.adjusted
    }

    pub fn used(&self) -> i32 {
        self.taken + self.pending
    }
}

pub async fn lock_balance(
    db: &mut PgConnection,
    grant: &Grant,
    kind: Uuid,
    year: i32,
) -> Result<Option<Counts>> {
    sqlx::query_as(
        "SELECT carry_cap, entitled, carried, adjusted, pending, taken FROM leave_balances
         WHERE employee_id = $1 AND leave_type_id = $2 AND year = $3 FOR UPDATE",
    )
    .bind(grant.employee())
    .bind(kind)
    .bind(year)
    .fetch_optional(db)
    .await
}

/// `false` when the row is there already; a second writer of it waits for the first.
pub async fn insert_balance(
    db: &mut PgConnection,
    grant: &Grant,
    kind: &LeaveType,
    year: i32,
    entitled: i32,
    carried: i32,
) -> Result<bool> {
    let done = sqlx::query(
        "INSERT INTO leave_balances
            (employee_id, leave_type_id, year, annual, monthly, carry_cap, entitled, carried)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT DO NOTHING",
    )
    .bind(grant.employee())
    .bind(kind.id)
    .bind(year)
    .bind(kind.annual_half_days)
    .bind(kind.accrual == Accrual::Monthly)
    .bind(kind.carry_cap_half_days)
    .bind(entitled)
    .bind(carried)
    .execute(db)
    .await?;
    Ok(done.rows_affected() > 0)
}

pub async fn save_balance(
    db: &mut PgConnection,
    grant: &Grant,
    kind: Uuid,
    year: i32,
    counts: &Counts,
) -> Result<()> {
    sqlx::query(
        "UPDATE leave_balances SET carried = $4, adjusted = $5, pending = $6, taken = $7
         WHERE employee_id = $1 AND leave_type_id = $2 AND year = $3",
    )
    .bind(grant.employee())
    .bind(kind)
    .bind(year)
    .bind(counts.carried)
    .bind(counts.adjusted)
    .bind(counts.pending)
    .bind(counts.taken)
    .execute(db)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
pub struct YearRow {
    pub leave_type_id: Uuid,
    pub year: i32,
    pub annual: i32,
    #[sqlx(flatten)]
    pub counts: Counts,
}

/// Every balance row of one person, locked, each type by year.
pub async fn lock_years(db: &mut PgConnection, grant: &Grant) -> Result<Vec<YearRow>> {
    sqlx::query_as(
        "SELECT leave_type_id, year, annual, carry_cap, entitled, carried, adjusted, pending, taken
         FROM leave_balances WHERE employee_id = $1 ORDER BY leave_type_id, year FOR UPDATE",
    )
    .bind(grant.employee())
    .fetch_all(db)
    .await
}

/// What a corrected hire date changes in one row.
pub async fn set_year(
    db: &mut PgConnection,
    grant: &Grant,
    kind: Uuid,
    year: i32,
    counts: &Counts,
) -> Result<()> {
    sqlx::query(
        "UPDATE leave_balances SET entitled = $4, carried = $5
         WHERE employee_id = $1 AND leave_type_id = $2 AND year = $3",
    )
    .bind(grant.employee())
    .bind(kind)
    .bind(year)
    .bind(counts.entitled)
    .bind(counts.carried)
    .execute(db)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
pub struct BalanceRow {
    pub leave_type_id: Uuid,
    pub name: String,
    pub name_ar: Option<String>,
    pub confidential: bool,
    pub annual: i32,
    pub monthly: bool,
    /// What limits the carry-over out of this year.
    pub next_cap: i32,
    #[sqlx(flatten)]
    pub counts: Counts,
}

pub async fn balances(db: &mut PgConnection, grant: &Grant, year: i32) -> Result<Vec<BalanceRow>> {
    sqlx::query_as(
        "SELECT b.leave_type_id, t.name, t.name_ar, t.confidential, b.annual, b.monthly,
                coalesce(n.carry_cap, t.carry_cap_half_days) AS next_cap,
                b.carry_cap, b.entitled, b.carried, b.adjusted, b.pending, b.taken
         FROM leave_balances b
         JOIN leave_types t ON t.id = b.leave_type_id
         LEFT JOIN leave_balances n ON n.employee_id = b.employee_id
              AND n.leave_type_id = b.leave_type_id AND n.year = b.year + 1
         WHERE b.employee_id = $1 AND b.year = $2 ORDER BY lower(t.name), t.id",
    )
    .bind(grant.employee())
    .bind(year)
    .fetch_all(db)
    .await
}

pub async fn insert_adjustment(
    db: &mut PgConnection,
    grant: &Grant,
    input: &AdjustmentInput,
    by: Uuid,
) -> Result<Uuid> {
    sqlx::query_scalar(
        "INSERT INTO leave_adjustments
            (employee_id, leave_type_id, year, half_days, reason, created_by)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
    )
    .bind(grant.employee())
    .bind(input.leave_type_id)
    .bind(input.year)
    .bind(input.half_days)
    .bind(&input.reason)
    .bind(by)
    .fetch_one(db)
    .await
}

pub async fn adjustments(
    db: &mut PgConnection,
    grant: &Grant,
    year: i32,
) -> Result<Vec<Adjustment>> {
    sqlx::query_as(
        r#"SELECT a.leave_type_id, a.half_days, a.reason,
                  to_char(a.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS"Z"') AS at,
                  u.email AS recorded_by
           FROM leave_adjustments a LEFT JOIN users u ON u.id = a.created_by
           WHERE a.employee_id = $1 AND a.year = $2 ORDER BY a.id"#,
    )
    .bind(grant.employee())
    .bind(year)
    .fetch_all(db)
    .await
}

#[derive(sqlx::FromRow)]
pub struct Counted {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub full_name: String,
    /// Of an account that can sign in.
    pub user_id: Option<Uuid>,
    pub email: Option<String>,
    pub locale: Option<Locale>,
    pub leave_type_id: Uuid,
    pub tracks_balance: bool,
    pub approved: bool,
    pub start_date: Date,
    pub end_date: Date,
    pub starts_midday: bool,
    pub ends_midday: bool,
    pub half_days: i32,
    pub work_days: Vec<i16>,
}

macro_rules! counted {
    ($tail:literal) => {
        concat!(
            "SELECT r.id, r.employee_id, e.full_name, u.id AS user_id, u.email, u.locale,
                    r.leave_type_id, t.tracks_balance,
                    r.status = 'approved' AS approved, r.start_date, r.end_date, r.starts_midday,
                    r.ends_midday, r.half_days, r.work_days
             FROM leave_requests r
             JOIN employees e ON e.id = r.employee_id
             JOIN leave_types t ON t.id = r.leave_type_id
             LEFT JOIN live_accounts u ON u.id = e.user_id AND u.password_hash IS NOT NULL
             WHERE r.status IN ('pending', 'approved') AND ",
            $tail
        )
    };
}

/// The pending and approved requests that contain `day` and have not ended, locked.
pub async fn requests_on(db: &mut PgConnection, day: Date, today: Date) -> Result<Vec<Counted>> {
    sqlx::query_as(counted!(
        "$1 BETWEEN r.start_date AND r.end_date AND r.end_date >= $2
         ORDER BY r.employee_id, r.leave_type_id, r.start_date, r.id
         FOR UPDATE OF r"
    ))
    .bind(day)
    .bind(today)
    .fetch_all(db)
    .await
}

/// One person's pending and approved requests that reach past `day`, locked.
pub async fn requests_after(
    db: &mut PgConnection,
    grant: &Grant,
    day: Date,
) -> Result<Vec<Counted>> {
    sqlx::query_as(counted!(
        "r.employee_id = $1 AND r.end_date > $2 ORDER BY r.leave_type_id, r.start_date FOR UPDATE OF r"
    ))
    .bind(grant.employee())
    .bind(day)
    .fetch_all(db)
    .await
}

/// Ends a request on `day` at its new cost, or cancels it when nothing is left.
pub async fn cut(db: &mut PgConnection, request: Uuid, day: Date, cost: Option<i32>) -> Result<()> {
    sqlx::query(
        "UPDATE leave_requests SET
                end_date = CASE WHEN $3::int IS NULL THEN end_date ELSE $2 END,
                ends_midday = ends_midday AND $3::int IS NULL,
                half_days = coalesce($3, half_days),
                status = CASE WHEN $3::int IS NULL THEN 'cancelled' ELSE status END
         WHERE id = $1",
    )
    .bind(request)
    .bind(day)
    .bind(cost)
    .execute(db)
    .await?;
    Ok(())
}

/// (type, year, the year's amount as the row was made, entitled) of every balance row.
pub async fn entitled(db: &mut PgConnection, grant: &Grant) -> Result<Vec<(Uuid, i32, i32, i32)>> {
    sqlx::query_as(
        "SELECT leave_type_id, year, annual, entitled FROM leave_balances
         WHERE employee_id = $1 ORDER BY leave_type_id, year",
    )
    .bind(grant.employee())
    .fetch_all(db)
    .await
}

pub async fn set_entitled(
    db: &mut PgConnection,
    grant: &Grant,
    kind: Uuid,
    year: i32,
    entitled: i32,
) -> Result<()> {
    sqlx::query(
        "UPDATE leave_balances SET entitled = $4
         WHERE employee_id = $1 AND leave_type_id = $2 AND year = $3",
    )
    .bind(grant.employee())
    .bind(kind)
    .bind(year)
    .bind(entitled)
    .execute(db)
    .await?;
    Ok(())
}

/// A request that no longer costs anything is cancelled; it keeps its old cost.
pub async fn set_cost(db: &mut PgConnection, request: Uuid, half_days: Option<i32>) -> Result<()> {
    sqlx::query(
        "UPDATE leave_requests SET half_days = coalesce($2, half_days),
                status = CASE WHEN $2::int IS NULL THEN 'cancelled' ELSE status END
         WHERE id = $1",
    )
    .bind(request)
    .bind(half_days)
    .execute(db)
    .await?;
    Ok(())
}
