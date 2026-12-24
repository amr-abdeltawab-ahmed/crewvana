//! Private data and contracts are reached with a `Grant`, never with a bare id.

use sqlx::PgConnection;
use time::Date;
use uuid::Uuid;

use crate::{
    model::{auth::AccountStatus, employees::*},
    service::access::Grant,
};

type Result<T> = sqlx::Result<T>;

/// What a `DirectoryEntry` is read from, after any columns of its own.
macro_rules! entry {
    ($($more:literal)?) => {
        concat!(
            "SELECT e.id, e.number, e.full_name, e.work_email,
                    e.department_id, d.name AS department, d.name_ar AS department_ar,
                    e.position_id, p.title AS position, p.title_ar AS position_ar,
                    e.manager_id, m.full_name AS manager", $($more,)? "
             FROM employees e
             LEFT JOIN departments d ON d.id = e.department_id
             LEFT JOIN positions p ON p.id = e.position_id
             LEFT JOIN employees m ON m.id = e.manager_id "
        )
    };
}

pub async fn directory(
    db: &mut PgConnection,
    search: Option<&str>,
    after: Option<Uuid>,
    limit: i64,
) -> Result<Vec<DirectoryEntry>> {
    sqlx::query_as(concat!(
        entry!(),
        "WHERE ($1::text IS NULL OR strpos(lower(e.full_name), lower($1)) > 0
                                OR strpos(coalesce(e.work_email, ''), lower($1)) > 0)
           AND ($2::uuid IS NULL
                OR (e.full_name, e.id) > (SELECT full_name, id FROM employees WHERE id = $2))
         ORDER BY e.full_name, e.id LIMIT $3",
    ))
    .bind(search)
    .bind(after)
    .bind(limit)
    .fetch_all(db)
    .await
}

/// Everyone whose last day has not passed, in the company's time zone.
pub async fn present(db: &mut PgConnection) -> Result<Vec<DirectoryEntry>> {
    sqlx::query_as(concat!(
        entry!(),
        "WHERE e.last_day IS NULL
            OR e.last_day >= (SELECT (now() AT TIME ZONE time_zone)::date FROM company)
         ORDER BY e.full_name, e.id",
    ))
    .fetch_all(db)
    .await
}

/// `None` when there is no such employee; otherwise whether they report to `manager`, and
/// whether they are erased.
pub async fn reports_to(
    db: &mut PgConnection,
    employee: Uuid,
    manager: Option<Uuid>,
) -> Result<Option<(bool, bool)>> {
    sqlx::query_as(
        "SELECT coalesce(manager_id = $2, false), erased_at IS NOT NULL
         FROM employees WHERE id = $1",
    )
    .bind(employee)
    .bind(manager)
    .fetch_optional(db)
    .await
}

#[derive(sqlx::FromRow)]
pub struct Record {
    #[sqlx(flatten)]
    pub entry: DirectoryEntry,
    pub hire_date: String,
    pub last_day: Option<String>,
    pub erased: bool,
    pub account: AccountStatus,
}

pub async fn record(db: &mut PgConnection, grant: &Grant) -> Result<Record> {
    sqlx::query_as(concat!(
        entry!(
            ", e.hire_date::text AS hire_date, e.last_day::text AS last_day,
               e.erased_at IS NOT NULL AS erased,
               CASE WHEN u.id IS NULL THEN 'none' WHEN u.disabled_at IS NOT NULL THEN 'disabled'
                    WHEN u.password_hash IS NULL THEN 'invited' ELSE 'active' END AS account"
        ),
        "LEFT JOIN users u ON u.id = e.user_id WHERE e.id = $1",
    ))
    .bind(grant.employee())
    .fetch_one(db)
    .await
}

pub async fn insert(db: &mut PgConnection, input: &NewEmployee, hired: Date) -> Result<Uuid> {
    sqlx::query_scalar(
        "INSERT INTO employees
            (full_name, work_email, hire_date, department_id, position_id, manager_id)
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING id",
    )
    .bind(&input.record.full_name)
    .bind(&input.record.work_email)
    .bind(hired)
    .bind(input.department_id)
    .bind(input.position_id)
    .bind(input.manager_id)
    .fetch_one(db)
    .await
}

pub async fn update(
    db: &mut PgConnection,
    grant: &Grant,
    input: &EmployeeInput,
    hired: Date,
) -> Result<()> {
    sqlx::query(
        "UPDATE employees SET full_name = $2, work_email = $3, hire_date = $4 WHERE id = $1",
    )
    .bind(grant.employee())
    .bind(&input.full_name)
    .bind(&input.work_email)
    .bind(hired)
    .execute(db)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
pub struct Invitee {
    pub full_name: String,
    pub work_email: Option<String>,
    pub user_id: Option<Uuid>,
    /// The last day has passed.
    pub left: bool,
}

/// Locks the record, so that two changes made from it take turns.
pub async fn lock(db: &mut PgConnection, grant: &Grant) -> Result<Invitee> {
    sqlx::query_as(
        "SELECT full_name, work_email, user_id,
                coalesce(last_day < (SELECT (now() AT TIME ZONE time_zone)::date FROM company),
                         false) AS left
         FROM employees WHERE id = $1 FOR UPDATE",
    )
    .bind(grant.employee())
    .fetch_one(db)
    .await
}

pub async fn link(db: &mut PgConnection, grant: &Grant, user: Uuid) -> Result<()> {
    sqlx::query("UPDATE employees SET user_id = $2 WHERE id = $1")
        .bind(grant.employee())
        .bind(user)
        .execute(db)
        .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
pub struct PrivateRow {
    pub birth_date: Option<String>,
    pub personal_email: Option<String>,
    pub phone: Option<String>,
    pub address: Option<String>,
    pub emergency_contact: Option<String>,
    pub national_id_sealed: Option<Vec<u8>>,
    pub bank_account_sealed: Option<Vec<u8>>,
    pub version: String,
}

pub async fn private(db: &mut PgConnection, grant: &Grant) -> Result<Option<PrivateRow>> {
    sqlx::query_as(
        "SELECT birth_date::text AS birth_date, personal_email, phone, address, emergency_contact,
                national_id_sealed, bank_account_sealed, xmin::text AS version
         FROM employee_private WHERE employee_id = $1",
    )
    .bind(grant.employee())
    .fetch_optional(db)
    .await
}

pub async fn save_private(
    db: &mut PgConnection,
    grant: &Grant,
    input: &Private,
    birth_date: Option<Date>,
    national_id: Option<Vec<u8>>,
    bank_account: Option<Vec<u8>>,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO employee_private VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         ON CONFLICT (employee_id) DO UPDATE SET
            birth_date = $2, personal_email = $3, phone = $4, address = $5,
            emergency_contact = $6, national_id_sealed = $7, bank_account_sealed = $8",
    )
    .bind(grant.employee())
    .bind(birth_date)
    .bind(&input.personal_email)
    .bind(&input.phone)
    .bind(&input.address)
    .bind(&input.emergency_contact)
    .bind(national_id)
    .bind(bank_account)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn contracts(db: &mut PgConnection, grant: &Grant) -> Result<Vec<Contract>> {
    sqlx::query_as(
        "SELECT id, kind, lower(during)::text AS start, (upper(during) - 1)::text AS end,
                monthly_salary_minor AS salary_minor
         FROM contracts WHERE employee_id = $1 ORDER BY during DESC",
    )
    .bind(grant.employee())
    .fetch_all(db)
    .await
}

pub async fn contract_owner(db: &mut PgConnection, contract: Uuid) -> Result<Option<Uuid>> {
    sqlx::query_scalar("SELECT employee_id FROM contracts WHERE id = $1")
        .bind(contract)
        .fetch_optional(db)
        .await
}

pub async fn insert_contract(
    db: &mut PgConnection,
    grant: &Grant,
    kind: ContractKind,
    start: Date,
    end: Option<Date>,
    salary: i64,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO contracts (employee_id, kind, during, monthly_salary_minor)
         VALUES ($1, $2, daterange($3, $4, '[]'), $5)",
    )
    .bind(grant.employee())
    .bind(kind)
    .bind(start)
    .bind(end)
    .bind(salary)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn update_contract(
    db: &mut PgConnection,
    grant: &Grant,
    contract: Uuid,
    kind: ContractKind,
    start: Date,
    end: Option<Date>,
    salary: i64,
) -> Result<()> {
    sqlx::query(
        "UPDATE contracts SET kind = $3, during = daterange($4, $5, '[]'), monthly_salary_minor = $6
         WHERE id = $2 AND employee_id = $1",
    )
    .bind(grant.employee())
    .bind(contract)
    .bind(kind)
    .bind(start)
    .bind(end)
    .bind(salary)
    .execute(db)
    .await?;
    Ok(())
}
