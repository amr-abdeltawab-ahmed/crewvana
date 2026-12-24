//! Payroll. Every write of something a run is computed from first locks the company row.

use sqlx::PgConnection;
use time::Date;
use uuid::Uuid;

use crate::{
    model::{Locale, payroll::*},
    service::access::Grant,
};

type Result<T> = sqlx::Result<T>;

macro_rules! components {
    () => {
        "SELECT id, name, name_ar, kind, amount_minor, percent_bp FROM pay_components "
    };
}

pub async fn components(db: &mut PgConnection) -> Result<Vec<PayComponent>> {
    sqlx::query_as(concat!(components!(), "ORDER BY lower(name), id"))
        .fetch_all(db)
        .await
}

pub async fn component(db: &mut PgConnection, id: Uuid) -> Result<Option<PayComponent>> {
    sqlx::query_as(concat!(components!(), "WHERE id = $1 FOR UPDATE"))
        .bind(id)
        .fetch_optional(db)
        .await
}

pub async fn holds(db: &mut PgConnection, employee: Uuid, component: Uuid) -> Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM employee_components
                        WHERE employee_id = $1 AND component_id = $2)",
    )
    .bind(employee)
    .bind(component)
    .fetch_one(db)
    .await
}

/// Adds a component, or changes the one named.
pub async fn save_component(
    db: &mut PgConnection,
    id: Option<Uuid>,
    input: &PayComponentInput,
) -> Result<PayComponent> {
    sqlx::query_as(
        "INSERT INTO pay_components (id, name, name_ar, kind, amount_minor, percent_bp)
         VALUES (coalesce($1, uuidv7()), $2, $3, $4, $5, $6)
         ON CONFLICT (id) DO UPDATE SET name = $2, name_ar = $3, kind = $4, amount_minor = $5,
             percent_bp = $6
         RETURNING id, name, name_ar, kind, amount_minor, percent_bp",
    )
    .bind(id)
    .bind(&input.name)
    .bind(&input.name_ar)
    .bind(input.kind)
    .bind(input.amount_minor)
    .bind(input.percent_bp)
    .fetch_one(db)
    .await
}

/// In the order they are applied.
pub async fn rules(db: &mut PgConnection) -> Result<Vec<PayRule>> {
    sqlx::query_as(
        "SELECT id, name, name_ar, cap_minor, brackets, position, enabled FROM pay_rules
         ORDER BY position, id",
    )
    .fetch_all(db)
    .await
}

/// `None` when the rule named does not exist.
pub async fn save_rule(
    db: &mut PgConnection,
    id: Option<Uuid>,
    input: &PayRuleInput,
) -> Result<Option<PayRule>> {
    let sql = match id {
        None => {
            "INSERT INTO pay_rules (name, name_ar, cap_minor, brackets, position, enabled)
             VALUES ($1, $2, $3, $4, $5, $6)
             RETURNING id, name, name_ar, cap_minor, brackets, position, enabled"
        }
        Some(_) => {
            "UPDATE pay_rules SET name = $1, name_ar = $2, cap_minor = $3, brackets = $4,
                    position = $5, enabled = $6
             WHERE id = $7
             RETURNING id, name, name_ar, cap_minor, brackets, position, enabled"
        }
    };
    let query = sqlx::query_as(sql)
        .bind(&input.name)
        .bind(&input.name_ar)
        .bind(input.cap_minor)
        .bind(sqlx::types::Json(&input.brackets))
        .bind(input.position)
        .bind(input.enabled);
    match id {
        Some(id) => query.bind(id).fetch_optional(db).await,
        None => query.fetch_optional(db).await,
    }
}

pub async fn assigned(db: &mut PgConnection, grant: &Grant) -> Result<Vec<Uuid>> {
    sqlx::query_scalar(
        "SELECT component_id FROM employee_components WHERE employee_id = $1 ORDER BY component_id",
    )
    .bind(grant.employee())
    .fetch_all(db)
    .await
}

pub async fn assign(db: &mut PgConnection, grant: &Grant, components: &[Uuid]) -> Result<()> {
    sqlx::query("DELETE FROM employee_components WHERE employee_id = $1")
        .bind(grant.employee())
        .execute(&mut *db)
        .await?;
    sqlx::query(
        "INSERT INTO employee_components (employee_id, component_id)
         SELECT $1, unnest($2::uuid[])",
    )
    .bind(grant.employee())
    .bind(components)
    .execute(db)
    .await?;
    Ok(())
}

macro_rules! adjustments {
    ($tail:literal) => {
        concat!(
            "SELECT a.id, a.employee_id, e.full_name AS employee, a.amount_minor, a.reason,
                    a.source, to_char(a.for_period, 'YYYY-MM') AS for_period, a.run_id
             FROM pay_adjustments a JOIN employees e ON e.id = a.employee_id ",
            $tail
        )
    };
}

/// Newest first.
pub async fn adjustments(
    db: &mut PgConnection,
    employee: Option<Uuid>,
    before: Option<Uuid>,
    limit: i64,
) -> Result<Vec<PayAdjustment>> {
    sqlx::query_as(adjustments!(
        "WHERE ($1::uuid IS NULL OR a.employee_id = $1) AND ($2::uuid IS NULL OR a.id < $2)
         ORDER BY a.id DESC LIMIT $3"
    ))
    .bind(employee)
    .bind(before)
    .bind(limit)
    .fetch_all(db)
    .await
}

pub async fn adjustment(db: &mut PgConnection, id: Uuid) -> Result<Option<PayAdjustment>> {
    sqlx::query_as(adjustments!("WHERE a.id = $1"))
        .bind(id)
        .fetch_optional(db)
        .await
}

/// What the next run has to pay, in an order that only its content decides.
pub async fn unapplied(db: &mut PgConnection) -> Result<Vec<PayAdjustment>> {
    sqlx::query_as(adjustments!(
        "WHERE a.run_id IS NULL ORDER BY a.source, a.for_period, a.id"
    ))
    .fetch_all(db)
    .await
}

pub async fn insert_adjustment(
    db: &mut PgConnection,
    grant: &Grant,
    amount: i64,
    reason: &str,
    by: Uuid,
) -> Result<Uuid> {
    sqlx::query_scalar(
        "INSERT INTO pay_adjustments (employee_id, amount_minor, reason, source, created_by)
         VALUES ($1, $2, $3, 'manual', $4) RETURNING id",
    )
    .bind(grant.employee())
    .bind(amount)
    .bind(reason)
    .bind(by)
    .fetch_one(db)
    .await
}

pub async fn delete_adjustment(db: &mut PgConnection, id: Uuid) -> Result<()> {
    sqlx::query("DELETE FROM pay_adjustments WHERE id = $1")
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// Corrections of that month that finalized runs have paid.
pub async fn applied(db: &mut PgConnection, employee: Uuid, month: Date) -> Result<i64> {
    sqlx::query_scalar(
        "SELECT coalesce(sum(amount_minor), 0)::bigint FROM pay_adjustments
         WHERE employee_id = $1 AND for_period = $2 AND source = 'correction'
           AND run_id IS NOT NULL",
    )
    .bind(employee)
    .bind(month)
    .fetch_one(db)
    .await
}

pub async fn pending(db: &mut PgConnection, employee: Uuid, month: Date) -> Result<Option<i64>> {
    sqlx::query_scalar(
        "SELECT amount_minor FROM pay_adjustments
         WHERE employee_id = $1 AND for_period = $2 AND source = 'correction' AND run_id IS NULL",
    )
    .bind(employee)
    .bind(month)
    .fetch_optional(db)
    .await
}

/// Puts `amount` in the place of the pending correction; zero leaves none.
pub async fn replace_correction(
    db: &mut PgConnection,
    employee: Uuid,
    month: Date,
    amount: i64,
    reason: &str,
    by: Uuid,
) -> Result<()> {
    sqlx::query(
        "DELETE FROM pay_adjustments
         WHERE employee_id = $1 AND for_period = $2 AND source = 'correction' AND run_id IS NULL",
    )
    .bind(employee)
    .bind(month)
    .execute(&mut *db)
    .await?;
    sqlx::query(
        "INSERT INTO pay_adjustments
            (employee_id, amount_minor, reason, source, for_period, created_by)
         SELECT $1, $3, $4, 'correction', $2, $5 WHERE $3 <> 0",
    )
    .bind(employee)
    .bind(month)
    .bind(amount)
    .bind(reason)
    .bind(by)
    .execute(db)
    .await?;
    Ok(())
}

/// (hire date, last day).
pub async fn job(db: &mut PgConnection, employee: Uuid) -> Result<(Date, Option<Date>)> {
    sqlx::query_as("SELECT hire_date, last_day FROM employees WHERE id = $1")
        .bind(employee)
        .fetch_one(db)
        .await
}

/// Makes corrections of one person take turns. Leave writes hold this lock already.
pub async fn lock_employee(db: &mut PgConnection, employee: Uuid) -> Result<()> {
    sqlx::query("SELECT 1 FROM employees WHERE id = $1 FOR NO KEY UPDATE")
        .bind(employee)
        .execute(db)
        .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
pub struct Worker {
    pub id: Uuid,
    pub full_name: String,
    pub title: Option<String>,
    pub title_ar: Option<String>,
    pub hire_date: Date,
    pub last_day: Option<Date>,
    /// During any part of the month.
    pub employed: bool,
}

/// Everyone a run of this month is for.
pub async fn workers(db: &mut PgConnection, first: Date, last: Date) -> Result<Vec<Worker>> {
    sqlx::query_as(
        "SELECT e.id, e.full_name, p.title, p.title_ar, e.hire_date, e.last_day,
                e.hire_date <= $2 AND (e.last_day IS NULL OR e.last_day >= $1) AS employed
         FROM employees e LEFT JOIN positions p ON p.id = e.position_id
         WHERE (e.hire_date <= $2 AND (e.last_day IS NULL OR e.last_day >= $1))
            OR EXISTS (SELECT 1 FROM pay_adjustments a
                       WHERE a.employee_id = e.id AND a.run_id IS NULL)
         ORDER BY e.id",
    )
    .bind(first)
    .bind(last)
    .fetch_all(db)
    .await
}

#[derive(sqlx::FromRow)]
pub struct Term {
    pub employee_id: Uuid,
    pub start: Date,
    /// The day after the last one.
    pub until: Option<Date>,
    pub salary: i64,
}

/// Contracts touching these days, of one person or of everyone.
pub async fn terms(
    db: &mut PgConnection,
    employee: Option<Uuid>,
    first: Date,
    last: Date,
) -> Result<Vec<Term>> {
    sqlx::query_as(
        "SELECT employee_id, lower(during) AS start, upper(during) AS until,
                monthly_salary_minor AS salary
         FROM contracts
         WHERE ($1::uuid IS NULL OR employee_id = $1) AND during && daterange($2, $3, '[]')
         ORDER BY employee_id, during",
    )
    .bind(employee)
    .bind(first)
    .bind(last)
    .fetch_all(db)
    .await
}

#[derive(sqlx::FromRow)]
pub struct Unpaid {
    pub employee_id: Uuid,
    pub start_date: Date,
    pub end_date: Date,
    pub starts_midday: bool,
    pub ends_midday: bool,
}

/// Approved leave of unpaid types touching these days.
pub async fn unpaid(
    db: &mut PgConnection,
    employee: Option<Uuid>,
    first: Date,
    last: Date,
) -> Result<Vec<Unpaid>> {
    sqlx::query_as(
        "SELECT r.employee_id, r.start_date, r.end_date, r.starts_midday, r.ends_midday
         FROM leave_requests r JOIN leave_types t ON t.id = r.leave_type_id
         WHERE ($1::uuid IS NULL OR r.employee_id = $1) AND r.status = 'approved' AND NOT t.paid
           AND r.start_date <= $3 AND r.end_date >= $2",
    )
    .bind(employee)
    .bind(first)
    .bind(last)
    .fetch_all(db)
    .await
}

#[derive(sqlx::FromRow)]
pub struct Held {
    pub employee_id: Uuid,
    pub name: String,
    pub name_ar: Option<String>,
    pub kind: PayKind,
    pub amount_minor: Option<i64>,
    pub percent_bp: Option<i32>,
}

/// Everyone's components, earnings first.
pub async fn held(db: &mut PgConnection) -> Result<Vec<Held>> {
    sqlx::query_as(
        "SELECT ec.employee_id, c.name, c.name_ar, c.kind, c.amount_minor, c.percent_bp
         FROM employee_components ec JOIN pay_components c ON c.id = ec.component_id
         ORDER BY c.kind DESC, lower(c.name), c.id",
    )
    .fetch_all(db)
    .await
}

macro_rules! runs {
    ($filter:literal) => {
        concat!(
            "SELECT r.id, to_char(r.period, 'YYYY-MM') AS period, r.status,
                    count(p.id) AS payslips,
                    coalesce(sum(p.gross_minor), 0)::bigint AS gross_minor,
                    coalesce(sum(p.net_minor), 0)::bigint AS net_minor
             FROM payroll_runs r LEFT JOIN payslips p ON p.run_id = r.id ",
            $filter,
            " GROUP BY r.id ORDER BY r.period DESC"
        )
    };
}

pub async fn runs(db: &mut PgConnection) -> Result<Vec<PayrollRun>> {
    sqlx::query_as(runs!("")).fetch_all(db).await
}

pub async fn run(db: &mut PgConnection, id: Uuid) -> Result<Option<PayrollRun>> {
    sqlx::query_as(runs!("WHERE r.id = $1"))
        .bind(id)
        .fetch_optional(db)
        .await
}

/// (month, finalized), locked.
pub async fn lock_run(db: &mut PgConnection, id: Uuid) -> Result<Option<(Date, bool)>> {
    sqlx::query_as("SELECT period, status = 'finalized' FROM payroll_runs WHERE id = $1 FOR UPDATE")
        .bind(id)
        .fetch_optional(db)
        .await
}

pub async fn last_finalized(db: &mut PgConnection) -> Result<Option<Date>> {
    sqlx::query_scalar("SELECT max(period) FROM payroll_runs WHERE status = 'finalized'")
        .fetch_one(db)
        .await
}

pub async fn insert_run(db: &mut PgConnection, month: Date, by: Uuid) -> Result<Uuid> {
    sqlx::query_scalar("INSERT INTO payroll_runs (period, created_by) VALUES ($1, $2) RETURNING id")
        .bind(month)
        .bind(by)
        .fetch_one(db)
        .await
}

pub async fn delete_run(db: &mut PgConnection, id: Uuid) -> Result<()> {
    sqlx::query("DELETE FROM payroll_runs WHERE id = $1")
        .bind(id)
        .execute(db)
        .await?;
    Ok(())
}

/// (id, email, language) of the accounts, of those who can sign in, of the people in a run.
pub async fn accounts(db: &mut PgConnection, run: Uuid) -> Result<Vec<(Uuid, String, Locale)>> {
    sqlx::query_as(
        "SELECT u.id, u.email, u.locale FROM payslips p
         JOIN employees e ON e.id = p.employee_id
         JOIN users u ON u.id = e.user_id AND u.disabled_at IS NULL
              AND u.password_hash IS NOT NULL
         WHERE p.run_id = $1 ORDER BY u.id",
    )
    .bind(run)
    .fetch_all(db)
    .await
}

/// Takes the adjustments along: a draft holds every unapplied one.
pub async fn finalize(db: &mut PgConnection, id: Uuid, by: Uuid) -> Result<()> {
    sqlx::query("UPDATE pay_adjustments SET run_id = $1 WHERE run_id IS NULL")
        .bind(id)
        .execute(&mut *db)
        .await?;
    sqlx::query(
        "UPDATE payroll_runs SET status = 'finalized', finalized_by = $2, finalized_at = now()
         WHERE id = $1",
    )
    .bind(id)
    .bind(by)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn delete_slips(db: &mut PgConnection, run: Uuid) -> Result<()> {
    sqlx::query("DELETE FROM payslips WHERE run_id = $1")
        .bind(run)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn insert_slip(db: &mut PgConnection, run: Uuid, slip: &Slip) -> Result<()> {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO payslips
            (run_id, employee_id, employee_name, position_title, position_title_ar, work_days,
             period_half_days, paid_half_days, unpaid_half_days, base_minor, gross_minor,
             deductions_minor, net_minor)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13) RETURNING id",
    )
    .bind(run)
    .bind(slip.employee_id)
    .bind(&slip.employee_name)
    .bind(&slip.position_title)
    .bind(&slip.position_title_ar)
    .bind(&slip.work_days)
    .bind(slip.period_half_days)
    .bind(slip.paid_half_days)
    .bind(slip.unpaid_half_days)
    .bind(slip.base_minor)
    .bind(slip.gross_minor)
    .bind(slip.deductions_minor)
    .bind(slip.net_minor)
    .fetch_one(&mut *db)
    .await?;
    for (position, line) in (0_i32..).zip(&slip.lines) {
        sqlx::query(
            "INSERT INTO payslip_lines
                (payslip_id, position, kind, label, label_ar, amount_minor, fixed_minor, percent_bp)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(position)
        .bind(line.kind)
        .bind(&line.label)
        .bind(&line.label_ar)
        .bind(line.amount_minor)
        .bind(line.fixed_minor)
        .bind(line.percent_bp)
        .execute(&mut *db)
        .await?;
    }
    Ok(())
}

#[derive(Default)]
struct Filter {
    id: Option<Uuid>,
    run: Option<Uuid>,
    employee: Option<Uuid>,
    drafts: bool,
    before: Option<Date>,
    limit: Option<i64>,
}

/// A run's are in the order of the employees, a person's newest first.
async fn slips(db: &mut PgConnection, filter: Filter) -> Result<Vec<Payslip>> {
    let mut slips: Vec<Payslip> = sqlx::query_as(
        "SELECT p.id, p.run_id, to_char(r.period, 'YYYY-MM') AS period, r.status,
                c.currency::text AS currency, c.currency_decimals, p.employee_id,
                p.employee_name, p.position_title, p.position_title_ar, p.work_days,
                p.period_half_days, p.paid_half_days, p.unpaid_half_days, p.base_minor,
                p.gross_minor, p.deductions_minor, p.net_minor
         FROM payslips p JOIN payroll_runs r ON r.id = p.run_id CROSS JOIN company c
         WHERE ($1::uuid IS NULL OR p.id = $1) AND ($2::uuid IS NULL OR p.run_id = $2)
           AND ($3::uuid IS NULL OR p.employee_id = $3) AND ($4 OR r.status = 'finalized')
           AND ($5::date IS NULL OR r.period < $5)
         ORDER BY r.period DESC, p.employee_id LIMIT $6",
    )
    .bind(filter.id)
    .bind(filter.run)
    .bind(filter.employee)
    .bind(filter.drafts)
    .bind(filter.before)
    .bind(filter.limit)
    .fetch_all(&mut *db)
    .await?;
    for payslip in &mut slips {
        payslip.slip.lines = sqlx::query_as(
            "SELECT kind, label, label_ar, amount_minor, fixed_minor, percent_bp
             FROM payslip_lines WHERE payslip_id = $1 ORDER BY position",
        )
        .bind(payslip.id)
        .fetch_all(&mut *db)
        .await?;
    }
    Ok(slips)
}

/// For HR: every payslip of one run.
pub async fn run_slips(db: &mut PgConnection, run: Uuid) -> Result<Vec<Payslip>> {
    let filter = Filter {
        run: Some(run),
        drafts: true,
        ..Filter::default()
    };
    slips(db, filter).await
}

/// One person's, for whoever holds a grant; drafts only if asked.
pub async fn history(
    db: &mut PgConnection,
    grant: &Grant,
    id: Option<Uuid>,
    drafts: bool,
    before: Option<Date>,
    limit: i64,
) -> Result<Vec<Payslip>> {
    let filter = Filter {
        id,
        employee: Some(grant.employee()),
        drafts,
        before,
        limit: Some(limit),
        ..Filter::default()
    };
    slips(db, filter).await
}

/// For corrections, which no viewer reads.
pub async fn finalized(db: &mut PgConnection, employee: Uuid) -> Result<Vec<Payslip>> {
    let filter = Filter {
        employee: Some(employee),
        ..Filter::default()
    };
    slips(db, filter).await
}

pub async fn slip_owner(db: &mut PgConnection, id: Uuid) -> Result<Option<Uuid>> {
    sqlx::query_scalar("SELECT employee_id FROM payslips WHERE id = $1")
        .bind(id)
        .fetch_optional(db)
        .await
}
