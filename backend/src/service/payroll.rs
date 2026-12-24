//! Pay components, rules, adjustments, runs, corrections and payslips.
//!
//! Lock order, shared with leave: company row, account, employee record, balances and requests,
//! payroll run, adjustments. Whatever a run is computed from is written under the company row
//! `FOR SHARE`; a run is written under `FOR UPDATE`, so it sees one moment. A holiday locks
//! balances before employee records, which only its exclusive company lock makes safe.

use sqlx::{PgConnection, PgPool};
use time::{Date, Duration};
use uuid::Uuid;

use super::{
    Error, Problems, Result,
    access::{Action, Grant, Viewer, grant, require},
    check, date,
    employees::changed,
    events::{Recipient, audit, audit_entity, tell},
    i18n,
    leave::name_problems,
    leave_rules::{Span, request_cost},
    pay_rules::{self as pay, Component},
    pdf,
};
use crate::{
    App,
    model::{Locale, PAGE, Page, payroll::*},
    repository::{leave, payroll as repo},
};

/// The bound of a salary: sums stay far from overflowing.
const MOST: i64 = 1_000_000_000_000;

fn out_of_range() -> Error {
    anyhow::anyhow!("a pay amount is out of range").into()
}

/// The company row, `FOR SHARE`: no run is being written until this transaction ends.
pub async fn hold(db: &mut PgConnection) -> Result<()> {
    leave::lock_company(db, false).await?;
    Ok(())
}

pub async fn components(db: &PgPool, viewer: &Viewer) -> Result<Vec<PayComponent>> {
    require(viewer, Action::ManagePay)?;
    Ok(repo::components(&mut *db.acquire().await?).await?)
}

pub async fn save_component(
    db: &PgPool,
    viewer: &Viewer,
    id: Option<Uuid>,
    mut input: PayComponentInput,
) -> Result<PayComponent> {
    require(viewer, Action::ManagePay)?;
    let mut problems = Problems::new();
    name_problems(&mut problems, &mut input.name, &mut input.name_ar);
    match (input.amount_minor, input.percent_bp) {
        (Some(amount), None) if !(0..=MOST).contains(&amount) => {
            problems.insert("amount_minor", "amount_invalid");
        }
        (None, Some(bp)) if !(0..=10_000).contains(&bp) => {
            problems.insert("percent_bp", "percent_invalid");
        }
        (Some(_), None) | (None, Some(_)) => {}
        _ => {
            problems.insert("amount_minor", "amount_or_percent");
        }
    }
    check(problems)?;
    let mut tx = db.begin().await?;
    hold(&mut tx).await?;
    let mut fields = Vec::new();
    if let Some(id) = id {
        let old = repo::component(&mut tx, id).await?.ok_or(Error::NotFound)?;
        let money = changed([
            ("kind", old.kind != input.kind),
            ("amount_minor", old.amount_minor != input.amount_minor),
            ("percent_bp", old.percent_bp != input.percent_bp),
        ]);
        // Changing what one holds oneself changes one's own pay.
        if let Some(me) = viewer.employee_id
            && !money.is_empty()
            && !viewer.sole_hr
            && repo::holds(&mut tx, me, id).await?
        {
            return Err(Error::Forbidden);
        }
        fields = changed([
            ("name", old.name != input.name),
            ("name_ar", old.name_ar != input.name_ar),
        ]);
        fields.extend(money);
        if fields.is_empty() {
            return Ok(old);
        }
    }
    let saved = repo::save_component(&mut tx, id, &input).await?;
    let event = match id {
        Some(_) => "pay_component.updated",
        None => "pay_component.created",
    };
    audit_entity(&mut tx, viewer.user_id, event, None, saved.id, &fields).await?;
    tx.commit().await?;
    Ok(saved)
}

pub async fn rules(db: &PgPool, viewer: &Viewer) -> Result<Vec<PayRule>> {
    require(viewer, Action::ManagePay)?;
    Ok(repo::rules(&mut *db.acquire().await?).await?)
}

pub async fn save_rule(
    db: &PgPool,
    viewer: &Viewer,
    id: Option<Uuid>,
    mut input: PayRuleInput,
) -> Result<PayRule> {
    require(viewer, Action::ManagePay)?;
    let mut problems = Problems::new();
    name_problems(&mut problems, &mut input.name, &mut input.name_ar);
    if input
        .cap_minor
        .is_some_and(|cap| !(0..=MOST).contains(&cap))
    {
        problems.insert("cap_minor", "amount_invalid");
    }
    let b = &input.brackets;
    if !(1..=20).contains(&b.len())
        || b.iter()
            .any(|b| !(0..=MOST).contains(&b.over_minor) || !(0..=10_000).contains(&b.rate_bp))
        || b.windows(2).any(|w| w[0].over_minor >= w[1].over_minor)
    {
        problems.insert("brackets", "brackets_invalid");
    }
    if !(0..=1000).contains(&input.position) {
        problems.insert("position", "position_invalid");
    }
    check(problems)?;
    let mut tx = db.begin().await?;
    hold(&mut tx).await?;
    let saved = repo::save_rule(&mut tx, id, &input)
        .await?
        .ok_or(Error::NotFound)?;
    let event = match id {
        Some(_) => "pay_rule.updated",
        None => "pay_rule.created",
    };
    audit_entity(&mut tx, viewer.user_id, event, None, saved.id, &[]).await?;
    tx.commit().await?;
    Ok(saved)
}

pub async fn assigned(db: &PgPool, viewer: &Viewer, employee: Uuid) -> Result<AssignedComponents> {
    let db = &mut *db.acquire().await?;
    let grant = grant(db, viewer, Action::ManagePay, employee).await?;
    let component_ids = repo::assigned(db, &grant).await?;
    Ok(AssignedComponents { component_ids })
}

pub async fn assign(
    db: &PgPool,
    viewer: &Viewer,
    employee: Uuid,
    mut input: AssignedComponents,
) -> Result<()> {
    let mut tx = db.begin().await?;
    hold(&mut tx).await?;
    let grant = grant(&mut tx, viewer, Action::EditPay, employee).await?;
    input.component_ids.sort_unstable();
    input.component_ids.dedup();
    repo::lock_employee(&mut tx, employee).await?;
    if repo::assigned(&mut tx, &grant).await? == input.component_ids {
        return Ok(());
    }
    repo::assign(&mut tx, &grant, &input.component_ids).await?;
    let event = "employee_components.updated";
    audit(&mut tx, viewer.user_id, event, Some(employee), own(&grant)).await?;
    Ok(tx.commit().await?)
}

/// Touching one's own pay stands out in the log.
fn own(grant: &Grant) -> &'static [&'static str] {
    if grant.own() { &["self"] } else { &[] }
}

pub async fn adjustments(
    db: &PgPool,
    viewer: &Viewer,
    query: PayQuery,
) -> Result<Page<PayAdjustment>> {
    require(viewer, Action::ManagePay)?;
    let before = query.cursor.and_then(|c| c.parse().ok());
    let db = &mut *db.acquire().await?;
    let rows = repo::adjustments(db, query.employee_id, before, PAGE as i64 + 1).await?;
    Ok(Page::of(rows, |row| row.id.to_string()))
}

pub async fn add_adjustment(
    db: &PgPool,
    viewer: &Viewer,
    input: PayAdjustmentInput,
) -> Result<PayAdjustment> {
    require(viewer, Action::ManagePay)?;
    let mut tx = db.begin().await?;
    hold(&mut tx).await?;
    let employee = input.employee_id;
    let grant = grant(&mut tx, viewer, Action::EditPay, employee).await?;
    let reason = input.reason.trim();
    let mut problems = Problems::new();
    if input.amount_minor == 0 || !(-MOST..=MOST).contains(&input.amount_minor) {
        problems.insert("amount_minor", "amount_invalid");
    }
    if !(1..=500).contains(&reason.chars().count()) {
        problems.insert("reason", "reason_length");
    }
    check(problems)?;
    let amount = input.amount_minor;
    let id = repo::insert_adjustment(&mut tx, &grant, amount, reason, viewer.user_id).await?;
    let event = "pay_adjustment.created";
    audit_entity(
        &mut tx,
        viewer.user_id,
        event,
        Some(employee),
        id,
        own(&grant),
    )
    .await?;
    let made = repo::adjustment(&mut tx, id)
        .await?
        .ok_or(Error::NotFound)?;
    tx.commit().await?;
    Ok(made)
}

/// Only what HR entered and no run has paid.
pub async fn delete_adjustment(db: &PgPool, viewer: &Viewer, id: Uuid) -> Result<()> {
    require(viewer, Action::ManagePay)?;
    let mut tx = db.begin().await?;
    hold(&mut tx).await?;
    let old = repo::adjustment(&mut tx, id)
        .await?
        .ok_or(Error::NotFound)?;
    let grant = grant(&mut tx, viewer, Action::EditPay, old.employee_id).await?;
    if old.run_id.is_some() {
        return Err(Error::Conflict("adjustment_paid"));
    }
    if old.source != "manual" {
        return Err(Error::Conflict("adjustment_automatic"));
    }
    repo::delete_adjustment(&mut tx, id).await?;
    let event = "pay_adjustment.deleted";
    let employee = Some(old.employee_id);
    audit_entity(&mut tx, viewer.user_id, event, employee, id, own(&grant)).await?;
    Ok(tx.commit().await?)
}

fn last_of(first: Date) -> Date {
    let days = first.month().length(first.year());
    first.replace_day(days).unwrap_or(first)
}

/// (salary, paid half days) of each contract stretch within the month and the employment, and
/// the unpaid half days in them.
fn worked(
    month: Date,
    (hired, last_day): (Date, Option<Date>),
    terms: &[&repo::Term],
    unpaid: &[&repo::Unpaid],
    work_days: &[i16],
    holidays: &[Date],
) -> (Vec<(i64, i64)>, i64) {
    let mut away = 0;
    let mut parts = Vec::new();
    for term in terms {
        let from = month.max(hired).max(term.start);
        let mut to = last_of(month);
        if let Some(last) = last_day {
            to = to.min(last);
        }
        if let Some(end) = term.until.and_then(Date::previous_day) {
            to = to.min(end);
        }
        if from > to {
            continue;
        }
        let missed: i64 = unpaid
            .iter()
            .filter_map(|leave| {
                let span = Span {
                    start: leave.start_date,
                    end: leave.end_date,
                    starts_midday: leave.starts_midday,
                    ends_midday: leave.ends_midday,
                };
                request_cost(span.within(from, to), work_days, holidays)
            })
            .map(i64::from)
            .sum();
        away += missed;
        let days = pay::work_days_between(from, to, work_days);
        parts.push((term.salary, 2 * days - missed));
    }
    (parts, away)
}

fn line(kind: PayKind, label: &str, label_ar: Option<&str>, amount: i64) -> PayslipLine {
    PayslipLine {
        kind,
        label: label.to_owned(),
        label_ar: label_ar.map(str::to_owned),
        amount_minor: amount,
        fixed_minor: None,
        percent_bp: None,
    }
}

/// "Correction for 2027-03" in one language.
fn correction_label(locale: Locale, month: &str) -> String {
    i18n::t(locale, "pay_correction").replace("{month}", month)
}

fn sum(lines: &[PayslipLine], kind: PayKind) -> Result<i64> {
    let amounts = lines.iter().filter(|l| l.kind == kind);
    pay::total(amounts.map(|l| l.amount_minor)).ok_or_else(out_of_range)
}

/// Every payslip of one month from what is true now, in the order of the employees.
async fn calculate(db: &mut PgConnection, month: Date, work_days: &[i16]) -> Result<Vec<Slip>> {
    let last = last_of(month);
    let workers = repo::workers(db, month, last).await?;
    let terms = repo::terms(db, None, month, last).await?;
    let unpaid = repo::unpaid(db, None, month, last).await?;
    let holidays = leave::holiday_days(db, month, last).await?;
    let held = repo::held(db).await?;
    let rules = repo::rules(db).await?;
    let adjustments = repo::unapplied(db).await?;
    let period = 2 * pay::work_days_between(month, last, work_days);

    let (mut slips, mut uncontracted, mut negative) = (Vec::new(), Vec::new(), Vec::new());
    for worker in workers {
        let mine: Vec<_> = terms
            .iter()
            .filter(|t| t.employee_id == worker.id)
            .collect();
        let away: Vec<_> = unpaid
            .iter()
            .filter(|u| u.employee_id == worker.id)
            .collect();
        let job = (worker.hire_date, worker.last_day);
        let (parts, missed) = worked(month, job, &mine, &away, work_days, &holidays);
        if worker.employed && parts.is_empty() {
            uncontracted.push(worker.full_name);
            continue;
        }
        let paid: i64 = parts.iter().map(|part| part.1).sum();
        let base = pay::prorate(&parts, period).ok_or_else(out_of_range)?;

        let basic = |locale| i18n::t(locale, "pay_basic");
        let (en, ar) = (basic(Locale::En), basic(Locale::Ar));
        let mut lines = vec![line(PayKind::Earning, en, Some(ar), base)];
        let mut deductions = Vec::new();
        for c in held.iter().filter(|c| c.employee_id == worker.id) {
            let component = Component {
                deduction: c.kind == PayKind::Deduction,
                fixed_minor: c.amount_minor,
                percent_bp: c.percent_bp,
            };
            let amount =
                pay::component_amount(component, base, paid, period).ok_or_else(out_of_range)?;
            let made = PayslipLine {
                fixed_minor: c.amount_minor,
                percent_bp: c.percent_bp,
                ..line(c.kind, &c.name, c.name_ar.as_deref(), amount)
            };
            match component.deduction {
                true => deductions.push(made),
                false => lines.push(made),
            }
        }
        for a in adjustments.iter().filter(|a| a.employee_id == worker.id) {
            let (label, label_ar) = match &a.for_period {
                Some(of) => (
                    correction_label(Locale::En, of),
                    Some(correction_label(Locale::Ar, of)),
                ),
                None => (a.reason.clone(), None),
            };
            let amount = a.amount_minor;
            lines.push(line(PayKind::Earning, &label, label_ar.as_deref(), amount));
        }
        let gross = sum(&lines, PayKind::Earning)?;
        if gross < 0 {
            negative.push(worker.full_name);
            continue;
        }
        for rule in rules.iter().filter(|rule| rule.enabled) {
            let amount =
                pay::rule_amount(gross, rule.cap_minor, &rule.brackets).ok_or_else(out_of_range)?;
            let name_ar = rule.name_ar.as_deref();
            lines.push(line(PayKind::Deduction, &rule.name, name_ar, amount));
        }
        lines.append(&mut deductions);
        let taken = sum(&lines, PayKind::Deduction)?;
        let Some(net) = pay::net(gross, taken) else {
            negative.push(worker.full_name);
            continue;
        };
        slips.push(Slip {
            employee_id: worker.id,
            employee_name: worker.full_name,
            position_title: worker.title,
            position_title_ar: worker.title_ar,
            work_days: work_days.to_vec(),
            period_half_days: period as i32,
            paid_half_days: paid as i32,
            unpaid_half_days: missed as i32,
            base_minor: base,
            gross_minor: gross,
            deductions_minor: taken,
            net_minor: net,
            lines,
        });
    }
    if !uncontracted.is_empty() {
        return Err(Error::Named("no_contract", uncontracted));
    }
    if !negative.is_empty() {
        return Err(Error::Named("negative_pay", negative));
    }
    Ok(slips)
}

/// Brings the pending corrections of one person in line with what is true now. Call it after a
/// change to their contracts, dates or unpaid leave, in the same transaction, which must hold
/// the company row. Repeating it changes nothing.
pub async fn correct(db: &mut PgConnection, actor: Uuid, employee: Uuid) -> Result<()> {
    repo::lock_employee(db, employee).await?;
    let paid_slips = repo::finalized(db, employee).await?;
    let month_of = |period: &str| {
        date(&mut Problems::new(), "period", &format!("{period}-01")).ok_or_else(out_of_range)
    };
    // Newest first.
    let (Some(newest), Some(oldest)) = (paid_slips.first(), paid_slips.last()) else {
        return Ok(());
    };
    let (from, to) = (
        month_of(&oldest.period)?,
        last_of(month_of(&newest.period)?),
    );
    let terms = repo::terms(db, Some(employee), from, to).await?;
    let unpaid = repo::unpaid(db, Some(employee), from, to).await?;
    let job = repo::job(db, employee).await?;
    let terms: Vec<_> = terms.iter().collect();
    let unpaid: Vec<_> = unpaid.iter().collect();

    for payslip in &paid_slips {
        let (slip, month) = (&payslip.slip, month_of(&payslip.period)?);
        let holidays = leave::holiday_days(db, month, last_of(month)).await?;
        let week = &slip.work_days;
        let (parts, _) = worked(month, job, &terms, &unpaid, week, &holidays);
        let paid: i64 = parts.iter().map(|part| part.1).sum();
        let period = i64::from(slip.period_half_days);
        let base = pay::prorate(&parts, period).ok_or_else(out_of_range)?;

        let mut components = Vec::new();
        let mut on_payslip = slip.base_minor;
        for l in &slip.lines {
            if l.fixed_minor.is_none() && l.percent_bp.is_none() {
                continue;
            }
            let deduction = l.kind == PayKind::Deduction;
            on_payslip += if deduction {
                -l.amount_minor
            } else {
                l.amount_minor
            };
            components.push(Component {
                deduction,
                fixed_minor: l.fixed_minor,
                percent_bp: l.percent_bp,
            });
        }
        let now = pay::month_pay(base, &components, paid, period).ok_or_else(out_of_range)?;
        let applied = repo::applied(db, employee, month).await?;
        let owed = pay::correction(now, on_payslip, applied).ok_or_else(out_of_range)?;
        if repo::pending(db, employee, month).await?.unwrap_or(0) == owed {
            continue;
        }
        let reason = correction_label(Locale::En, &payslip.period);
        repo::replace_correction(db, employee, month, owed, &reason, actor).await?;
        audit(db, actor, "pay_adjustment.corrected", Some(employee), &[]).await?;
    }
    Ok(())
}

/// After a day became, or stopped being, a holiday: corrects everyone with approved unpaid
/// leave on it, also leave that has ended.
pub async fn correct_holiday(db: &mut PgConnection, actor: Uuid, day: Date) -> Result<()> {
    let leave = repo::unpaid(db, None, day, day).await?;
    let mut employees: Vec<_> = leave.iter().map(|leave| leave.employee_id).collect();
    employees.sort_unstable();
    employees.dedup();
    for employee in employees {
        correct(db, actor, employee).await?;
    }
    Ok(())
}

pub async fn runs(db: &PgPool, viewer: &Viewer) -> Result<Vec<PayrollRun>> {
    require(viewer, Action::ManagePay)?;
    Ok(repo::runs(&mut *db.acquire().await?).await?)
}

async fn detail(db: &mut PgConnection, id: Uuid) -> Result<PayrollRunDetail> {
    let run = repo::run(db, id).await?.ok_or(Error::NotFound)?;
    let items = repo::run_slips(db, id).await?;
    Ok(PayrollRunDetail { run, items })
}

/// A run shows everyone's pay, so reading one is logged.
pub async fn run(db: &PgPool, viewer: &Viewer, id: Uuid) -> Result<PayrollRunDetail> {
    require(viewer, Action::ManagePay)?;
    let mut tx = db.begin().await?;
    let found = detail(&mut tx, id).await?;
    audit_entity(&mut tx, viewer.user_id, "payroll_run.viewed", None, id, &[]).await?;
    tx.commit().await?;
    Ok(found)
}

async fn store(db: &mut PgConnection, run: Uuid, month: Date, work_days: &[i16]) -> Result<()> {
    for slip in calculate(db, month, work_days).await? {
        repo::insert_slip(db, run, &slip).await?;
    }
    Ok(())
}

/// Two starts of one month, or a second draft, are stopped by the two unique indexes.
pub async fn create_run(
    db: &PgPool,
    viewer: &Viewer,
    input: NewPayrollRun,
) -> Result<PayrollRunDetail> {
    require(viewer, Action::ManagePay)?;
    let mut tx = db.begin().await?;
    let company = leave::lock_company(&mut tx, true).await?;
    let mut problems = Problems::new();
    let month = date(&mut problems, "period", &format!("{}-01", input.period));
    // A finalized month cannot be undone and closes all before it.
    let limit = company.today.saturating_add(Duration::days(366));
    if month.is_some_and(|month| month > limit) {
        problems.insert("period", "period_too_far");
    }
    check(problems)?;
    let month = month.ok_or(Error::BadRequest)?;
    let closed = repo::last_finalized(&mut tx).await?;
    if closed.is_some_and(|last| month <= last) {
        return Err(Error::Conflict("period_closed"));
    }
    let id = repo::insert_run(&mut tx, month, viewer.user_id).await?;
    store(&mut tx, id, month, &company.work_days).await?;
    audit_entity(
        &mut tx,
        viewer.user_id,
        "payroll_run.created",
        None,
        id,
        &[],
    )
    .await?;
    let made = detail(&mut tx, id).await?;
    tx.commit().await?;
    Ok(made)
}

/// Locks the company row and the run, which must still be a draft. Returns its month.
async fn draft(db: &mut PgConnection, id: Uuid) -> Result<(Date, Vec<i16>)> {
    let company = leave::lock_company(db, true).await?;
    let (month, finalized) = repo::lock_run(db, id).await?.ok_or(Error::NotFound)?;
    match finalized {
        true => Err(Error::Conflict("already_finalized")),
        false => Ok((month, company.work_days)),
    }
}

pub async fn recalculate(db: &PgPool, viewer: &Viewer, id: Uuid) -> Result<PayrollRunDetail> {
    require(viewer, Action::ManagePay)?;
    let mut tx = db.begin().await?;
    let (month, work_days) = draft(&mut tx, id).await?;
    repo::delete_slips(&mut tx, id).await?;
    store(&mut tx, id, month, &work_days).await?;
    let event = "payroll_run.recalculated";
    audit_entity(&mut tx, viewer.user_id, event, None, id, &[]).await?;
    let made = detail(&mut tx, id).await?;
    tx.commit().await?;
    Ok(made)
}

pub async fn delete_run(db: &PgPool, viewer: &Viewer, id: Uuid) -> Result<()> {
    require(viewer, Action::ManagePay)?;
    let mut tx = db.begin().await?;
    draft(&mut tx, id).await?;
    repo::delete_run(&mut tx, id).await?;
    audit_entity(
        &mut tx,
        viewer.user_id,
        "payroll_run.deleted",
        None,
        id,
        &[],
    )
    .await?;
    Ok(tx.commit().await?)
}

/// Freezes the draft, if calculating it again gives exactly what was looked at.
pub async fn finalize(app: &App, viewer: &Viewer, id: Uuid) -> Result<()> {
    require(viewer, Action::ManagePay)?;
    let mut tx = app.db.begin().await?;
    let (month, work_days) = draft(&mut tx, id).await?;
    let now = calculate(&mut tx, month, &work_days).await?;
    let stored = repo::run_slips(&mut tx, id).await?;
    if !stored.iter().map(|payslip| &payslip.slip).eq(&now) {
        return Err(Error::Conflict("draft_outdated"));
    }
    repo::finalize(&mut tx, id, viewer.user_id).await?;
    if let Some(first) = stored.first() {
        payslips_published(&mut tx, app, id, &first.period).await?;
    }
    let event = "payroll_run.finalized";
    audit_entity(&mut tx, viewer.user_id, event, None, id, &[]).await?;
    Ok(tx.commit().await?)
}

/// Tells everyone in the run who can sign in, also whoever finalized it: the month, no amounts.
async fn payslips_published(
    db: &mut PgConnection,
    app: &App,
    run: Uuid,
    month: &str,
) -> Result<()> {
    let accounts = repo::accounts(db, run).await?;
    let to: Vec<Recipient> = accounts
        .iter()
        .map(|(user, email, locale)| (*user, email.as_str(), *locale))
        .collect();
    let values = [("month", month)];
    tell(db, app, "payslip_published", "/payslips", &to, &values).await
}

/// (file name, CSV).
pub async fn export(db: &PgPool, viewer: &Viewer, id: Uuid) -> Result<(String, Vec<u8>)> {
    require(viewer, Action::ManagePay)?;
    let mut tx = db.begin().await?;
    let found = detail(&mut tx, id).await?;
    let file = pdf::csv(&found.items)?;
    audit_entity(
        &mut tx,
        viewer.user_id,
        "payroll_run.exported",
        None,
        id,
        &[],
    )
    .await?;
    tx.commit().await?;
    Ok((format!("payroll-{}.csv", found.run.period), file))
}

/// Finalized ones for the person; HR also sees drafts.
pub async fn payslips(db: &PgPool, viewer: &Viewer, query: PayQuery) -> Result<Page<Payslip>> {
    let Some(employee) = query.employee_id.or(viewer.employee_id) else {
        return Ok(Page {
            items: Vec::new(),
            next: None,
        });
    };
    let mut tx = db.begin().await?;
    let grant = grant(&mut tx, viewer, Action::ViewPayslips, employee).await?;
    let before = query
        .cursor
        .and_then(|c| date(&mut Problems::new(), "cursor", &format!("{c}-01")));
    let limit = PAGE as i64 + 1;
    let rows = repo::history(&mut tx, &grant, None, viewer.is_hr, before, limit).await?;
    tx.commit().await?;
    Ok(Page::of(rows, |row| row.period.clone()))
}

pub async fn payslip(db: &PgPool, viewer: &Viewer, id: Uuid) -> Result<Payslip> {
    let mut tx = db.begin().await?;
    let employee = repo::slip_owner(&mut tx, id)
        .await?
        .ok_or(Error::NotFound)?;
    let grant = grant(&mut tx, viewer, Action::ViewPayslips, employee).await?;
    let mut found = repo::history(&mut tx, &grant, Some(id), viewer.is_hr, None, 1).await?;
    let found = found.pop().ok_or(Error::NotFound)?;
    tx.commit().await?;
    Ok(found)
}

/// (file name, PDF), built from the frozen rows and never stored.
pub async fn payslip_pdf(
    db: &PgPool,
    viewer: &Viewer,
    id: Uuid,
    locale: Locale,
) -> Result<(String, Vec<u8>)> {
    let found = payslip(db, viewer, id).await?;
    let company = leave::lock_company(&mut *db.acquire().await?, false).await?;
    // A company that is renamed later prints its new name.
    let file = pdf::payslip(&company.name, &found, locale)?;
    Ok((format!("payslip-{}.pdf", found.period), file))
}
