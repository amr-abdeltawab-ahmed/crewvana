//! Leave types, holidays, the work week and balances.
//!
//! Every leave write locks the company row, then balance rows (by year), then requests.

use std::collections::BTreeSet;

use sqlx::{PgConnection, PgPool};
use time::Date;
use uuid::Uuid;

use super::payroll;

use super::{
    Error, Problems, Result,
    access::{Action, Grant, Relation, Viewer, allowed, grant, require},
    check, date,
    events::{audit, audit_entity, recipient, tell},
    leave_rules::{Span, accrued_by, carry_over, entitlement, request_cost},
};
use crate::{
    App,
    model::{auth::Company, leave::*},
    repository::{auth as accounts, leave as repo},
};

/// A year of half days.
const MOST: i32 = 732;

pub(super) fn name_problems(
    problems: &mut Problems,
    name: &mut String,
    name_ar: &mut Option<String>,
) {
    *name = name.trim().to_owned();
    *name_ar = name_ar
        .take()
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty());
    if !(1..=200).contains(&name.chars().count()) {
        problems.insert("name", "name_length");
    }
    if name_ar.as_ref().is_some_and(|n| n.chars().count() > 200) {
        problems.insert("name_ar", "name_length");
    }
}

pub async fn types(db: &PgPool) -> Result<Vec<LeaveType>> {
    Ok(repo::types(&mut *db.acquire().await?).await?)
}

/// Adds a type, or changes the one named. Balances that exist keep their year's policy.
pub async fn save_type(
    db: &PgPool,
    viewer: &Viewer,
    id: Option<Uuid>,
    mut input: LeaveTypeInput,
) -> Result<LeaveType> {
    require(viewer, Action::EditLeave)?;
    let mut problems = Problems::new();
    name_problems(&mut problems, &mut input.name, &mut input.name_ar);
    for (field, value) in [
        ("annual_half_days", input.annual_half_days),
        ("carry_cap_half_days", input.carry_cap_half_days),
    ] {
        if !(0..=MOST).contains(&value) {
            problems.insert(field, "days_invalid");
        }
    }
    let mut tx = db.begin().await?;
    let old = match id {
        Some(id) => Some(repo::lock_type(&mut tx, id).await?.ok_or(Error::NotFound)?),
        None => None,
    };
    let mut fields = Vec::new();
    if let Some(old) = &old {
        // Requests and payslips were made on these two.
        for (field, differs) in [
            ("paid", old.paid != input.paid),
            ("tracks_balance", old.tracks_balance != input.tracks_balance),
        ] {
            if differs {
                problems.insert(field, "cannot_change");
            }
        }
        fields = [
            ("name", old.name != input.name),
            ("name_ar", old.name_ar != input.name_ar),
            ("confidential", old.confidential != input.confidential),
            (
                "annual_half_days",
                old.annual_half_days != input.annual_half_days,
            ),
            ("accrual", old.accrual != input.accrual),
            (
                "carry_cap_half_days",
                old.carry_cap_half_days != input.carry_cap_half_days,
            ),
            ("archived", old.archived != input.archived),
        ]
        .into_iter()
        .filter_map(|(name, differs)| differs.then_some(name))
        .collect();
    }
    check(problems)?;
    if let Some(old) = old.filter(|_| fields.is_empty()) {
        return Ok(old);
    }
    let kind = repo::save_type(&mut tx, id, &input).await?;
    let event = match id {
        Some(_) => "leave_type.updated",
        None => "leave_type.created",
    };
    audit_entity(&mut tx, viewer.user_id, event, None, kind.id, &fields).await?;
    tx.commit().await?;
    Ok(kind)
}

pub async fn holidays(db: &PgPool, year: Option<i32>) -> Result<Vec<Holiday>> {
    Ok(repo::holidays(&mut *db.acquire().await?, year).await?)
}

pub async fn add_holiday(app: &App, viewer: &Viewer, mut input: Holiday) -> Result<Holiday> {
    require(viewer, Action::EditLeave)?;
    let mut problems = Problems::new();
    name_problems(&mut problems, &mut input.name, &mut input.name_ar);
    let day = date(&mut problems, "day", &input.day);
    check(problems)?;
    let day = day.ok_or(Error::BadRequest)?;

    let mut tx = app.db.begin().await?;
    let company = repo::lock_company(&mut tx, true).await?;
    repo::insert_holiday(&mut tx, day, &input).await?;
    recount(&mut tx, app, viewer, day, company.today).await?;
    payroll::correct_holiday(&mut tx, viewer.user_id, day).await?;
    audit(&mut tx, viewer.user_id, "holiday.created", None, &[]).await?;
    tx.commit().await?;
    Ok(input)
}

pub async fn delete_holiday(app: &App, viewer: &Viewer, day: &str) -> Result<()> {
    require(viewer, Action::EditLeave)?;
    let day = date(&mut Problems::new(), "day", day).ok_or(Error::NotFound)?;
    let mut tx = app.db.begin().await?;
    let company = repo::lock_company(&mut tx, true).await?;
    if !repo::delete_holiday(&mut tx, day).await? {
        return Err(Error::NotFound);
    }
    recount(&mut tx, app, viewer, day, company.today).await?;
    payroll::correct_holiday(&mut tx, viewer.user_id, day).await?;
    audit(&mut tx, viewer.user_id, "holiday.deleted", None, &[]).await?;
    Ok(tx.commit().await?)
}

/// Counts again the requests that contain a day that became, or stopped being, a holiday, and
/// moves their days. If anyone would be overdrawn, nothing changes and they are all named.
async fn recount(
    db: &mut PgConnection,
    app: &App,
    viewer: &Viewer,
    day: Date,
    today: Date,
) -> Result<()> {
    let mut overdrawn = BTreeSet::new();
    for request in repo::requests_on(db, day, today).await? {
        let holidays = repo::holiday_days(db, request.start_date, request.end_date).await?;
        let span = Span {
            start: request.start_date,
            end: request.end_date,
            starts_midday: request.starts_midday,
            ends_midday: request.ends_midday,
        };
        let cost = request_cost(span, &request.work_days, &holidays);
        let change = cost.unwrap_or(0) - request.half_days;
        if change == 0 {
            continue;
        }
        if request.tracks_balance {
            // Also the recorder's own: this is not an adjustment.
            let grant = grant(db, viewer, Action::ViewBalances, request.employee_id).await?;
            let by = match request.approved {
                true => Move {
                    taken: change,
                    ..Move::default()
                },
                false => Move {
                    pending: change,
                    ..Move::default()
                },
            };
            let year = request.start_date.year();
            if !move_days(db, &grant, request.leave_type_id, year, by).await? {
                overdrawn.insert(request.full_name);
                continue;
            }
        }
        repo::set_cost(db, request.id, cost).await?;
        payroll::correct(db, viewer.user_id, request.employee_id).await?;
        let event = match cost {
            Some(_) => "leave_request.recounted",
            None => "leave_request.cancelled",
        };
        let employee = Some(request.employee_id);
        audit_entity(
            db,
            viewer.user_id,
            event,
            employee,
            request.id,
            &["half_days"],
        )
        .await?;
        let kind = match cost {
            Some(_) => "leave_recounted",
            None => "leave_cancelled",
        };
        let email = request.email.as_deref();
        let to = recipient(request.user_id, email, request.locale, viewer.user_id);
        let (start, end) = (request.start_date.to_string(), request.end_date.to_string());
        let values = [("start", start.as_str()), ("end", &end)];
        tell(db, app, kind, "/leave", to.as_slice(), &values).await?;
    }
    match overdrawn.is_empty() {
        true => Ok(()),
        false => Err(Error::Named(
            "leave_overdrawn",
            overdrawn.into_iter().collect(),
        )),
    }
}

/// A row opened while a last day stood holds a smaller share. Gives each row what the
/// employment now allows, never less than it has.
pub async fn restore_entitled(
    db: &mut PgConnection,
    grant: &Grant,
    hired: Date,
    last_day: Option<Date>,
) -> Result<()> {
    for (kind, year, annual, has) in repo::entitled(db, grant).await? {
        let full = entitlement(annual, year, hired, last_day);
        if full > has {
            repo::set_entitled(db, grant, kind, year, full).await?;
            // Carries the difference into the later years.
            move_days(db, grant, kind, year, Move::default()).await?;
        }
    }
    Ok(())
}

/// Half days added to a balance row.
#[derive(Clone, Copy, Default)]
pub struct Move {
    pub adjusted: i32,
    pub pending: i32,
    pub taken: i32,
}

/// Changes one year's row and carries the difference into the later years. The company row
/// must be locked. `false` when a year would be overdrawn: the caller must then roll back.
pub async fn move_days(
    db: &mut PgConnection,
    grant: &Grant,
    kind: Uuid,
    mut year: i32,
    by: Move,
) -> Result<bool> {
    let mut row = repo::lock_balance(db, grant, kind, year)
        .await?
        .ok_or_else(|| anyhow::anyhow!("no balance row for {year}"))?;
    row.adjusted += by.adjusted;
    row.pending += by.pending;
    row.taken += by.taken;
    loop {
        if row.used() > row.available() {
            return Ok(false);
        }
        repo::save_balance(db, grant, kind, year, &row).await?;
        year += 1;
        // A statement of its own, so that a year opened while this one waited is seen.
        let Some(mut next) = repo::lock_balance(db, grant, kind, year).await? else {
            return Ok(true);
        };
        next.carried = carry_over(row.available(), row.used(), next.carry_cap);
        row = next;
    }
}

/// After a corrected hire date: what each existing year is entitled to, by that row's own
/// policy, and what follows from it into later years. The company row must be locked alone,
/// and the employee record already written.
pub async fn rehire(db: &mut PgConnection, grant: &Grant) -> Result<()> {
    let job = repo::employment(db, grant).await?;
    let mut before: Option<(Uuid, i32, repo::Counts)> = None;
    for row in repo::lock_years(db, grant).await? {
        let (kind, year, mut counts) = (row.leave_type_id, row.year, row.counts);
        counts.entitled = entitlement(row.annual, year, job.hire_date, job.last_day);
        if let Some((_, _, last)) = before.filter(|b| (b.0, b.1 + 1) == (kind, year)) {
            counts.carried = carry_over(last.available(), last.used(), counts.carry_cap);
        }
        if counts.used() > counts.available() {
            return Err(Error::Conflict("balance_too_low"));
        }
        repo::set_year(db, grant, kind, year, &counts).await?;
        before = Some((kind, year, counts));
    }
    Ok(())
}

/// Makes the rows of one type up to `year` where they are missing, and locks them. `None`
/// before the first year, and for an archived type without a row. The company row must be
/// locked.
pub async fn open_balance(
    db: &mut PgConnection,
    viewer: &Viewer,
    grant: &Grant,
    kind: &LeaveType,
    first_leave_year: i32,
    year: i32,
) -> Result<Option<repo::Counts>> {
    let job = repo::employment(db, grant).await?;
    let mut last: Option<repo::Counts> = None;
    for y in job.hire_date.year().max(first_leave_year)..=year {
        let mut row = repo::lock_balance(db, grant, kind.id, y).await?;
        if row.is_none() && !kind.archived {
            let entitled = entitlement(kind.annual_half_days, y, job.hire_date, job.last_day);
            let carried = last.map_or(0, |last| {
                carry_over(last.available(), last.used(), kind.carry_cap_half_days)
            });
            if repo::insert_balance(db, grant, kind, y, entitled, carried).await? {
                let employee = Some(grant.employee());
                audit_entity(
                    db,
                    viewer.user_id,
                    "leave_balance.opened",
                    employee,
                    kind.id,
                    &[],
                )
                .await?;
            }
            row = repo::lock_balance(db, grant, kind.id, y).await?;
        }
        last = row;
    }
    Ok(last)
}

/// Next year can be booked, so it can be looked at; nothing further.
fn too_far(year: i32, today: Date) -> bool {
    !(1900..=today.year() + 1).contains(&year)
}

pub async fn balances(
    db: &PgPool,
    viewer: &Viewer,
    employee: Uuid,
    year: Option<i32>,
) -> Result<Vec<Balance>> {
    let mut tx = db.begin().await?;
    let grant = grant(&mut tx, viewer, Action::ViewBalances, employee).await?;
    let company = repo::lock_company(&mut tx, false).await?;
    let year = year.unwrap_or(company.today.year());
    if too_far(year, company.today) {
        return Err(Error::Invalid([("year", "year_invalid")].into()));
    }
    let mut types = repo::types(&mut tx).await?;
    // Everyone opens rows in the same order, so two readers cannot deadlock.
    types.sort_by_key(|kind| kind.id);
    for kind in types.iter().filter(|kind| kind.tracks_balance) {
        let first = company.first_leave_year;
        open_balance(&mut tx, viewer, &grant, kind, first, year).await?;
    }
    let rows = repo::balances(&mut tx, &grant, year).await?;
    let mut adjustments = match viewer.is_hr {
        true => repo::adjustments(&mut tx, &grant, year).await?,
        false => Vec::new(),
    };
    let job = repo::employment(&mut tx, &grant).await?;
    // Next year is only shown: its rows keep following policy until something is booked.
    if year <= company.today.year() {
        tx.commit().await?;
    }
    let sees_confidential = viewer.is_hr || grant.own();
    Ok(rows
        .into_iter()
        .filter(|row| sees_confidential || !row.confidential)
        .map(|row| {
            let counts = row.counts;
            let accrued = accrued_by(
                row.monthly,
                row.annual,
                counts.entitled,
                year,
                job.hire_date,
                job.last_day,
                company.today,
            );
            let (mine, rest) = std::mem::take(&mut adjustments)
                .into_iter()
                .partition(|a| a.leave_type_id == row.leave_type_id);
            adjustments = rest;
            Balance {
                leave_type_id: row.leave_type_id,
                name: row.name,
                name_ar: row.name_ar,
                year,
                entitled: counts.entitled,
                carried: counts.carried,
                adjusted: counts.adjusted,
                taken: counts.taken,
                pending: counts.pending,
                accrued,
                available: accrued + counts.carried + counts.adjusted - counts.used(),
                lapses: (counts.available() - counts.used() - row.next_cap).max(0),
                adjustments: mine,
            }
        })
        .collect())
}

pub async fn adjust(
    db: &PgPool,
    viewer: &Viewer,
    employee: Uuid,
    mut input: AdjustmentInput,
) -> Result<()> {
    let mut tx = db.begin().await?;
    let grant = grant(&mut tx, viewer, Action::AdjustBalance, employee).await?;
    let company = repo::lock_company(&mut tx, false).await?;
    input.reason = input.reason.trim().to_owned();

    let mut problems = Problems::new();
    if input.half_days == 0 || !(-MOST..=MOST).contains(&input.half_days) {
        problems.insert("half_days", "half_days_invalid");
    }
    if !(1..=500).contains(&input.reason.chars().count()) {
        problems.insert("reason", "reason_length");
    }
    if too_far(input.year, company.today) {
        problems.insert("year", "year_invalid");
    }
    let types = repo::types(&mut tx).await?;
    let kind = types
        .iter()
        .find(|kind| kind.id == input.leave_type_id && kind.tracks_balance);
    if kind.is_none() {
        problems.insert("leave_type_id", "choice_unknown");
    }
    check(problems)?;
    let kind = kind.ok_or(Error::BadRequest)?;

    let first = company.first_leave_year;
    open_balance(&mut tx, viewer, &grant, kind, first, input.year)
        .await?
        .ok_or_else(|| Error::Invalid([("year", "year_invalid")].into()))?;
    let by = Move {
        adjusted: input.half_days,
        ..Move::default()
    };
    if !move_days(&mut tx, &grant, kind.id, input.year, by).await? {
        return Err(Error::Conflict("balance_too_low"));
    }
    let id = repo::insert_adjustment(&mut tx, &grant, &input, viewer.user_id).await?;
    let fields: &[&str] = if grant.own() { &["self"] } else { &[] };
    let event = "leave_balance.adjusted";
    audit_entity(&mut tx, viewer.user_id, event, Some(employee), id, fields).await?;
    Ok(tx.commit().await?)
}

/// The name and time zone are the admin's, the work week is HR's. A new week counts for
/// requests made afterwards.
pub async fn update_company(
    db: &PgPool,
    viewer: &Viewer,
    mut input: CompanyInput,
) -> Result<Company> {
    let may = |action| allowed(viewer, Relation::Other, action);
    if !may(Action::EditCompany) && !may(Action::EditLeave) {
        return Err(Error::Forbidden);
    }
    input.name = input.name.trim().to_owned();
    input.work_days.sort_unstable();
    input.work_days.dedup();

    let mut tx = db.begin().await?;
    let old = repo::lock_company(&mut tx, true).await?;
    let mut fields = Vec::new();
    for (field, differs, action) in [
        ("name", old.name != input.name, Action::EditCompany),
        (
            "time_zone",
            old.time_zone != input.time_zone,
            Action::EditCompany,
        ),
        (
            "work_days",
            old.work_days != input.work_days,
            Action::EditLeave,
        ),
    ] {
        if differs {
            require(viewer, action)?;
            fields.push(field);
        }
    }
    let mut problems = Problems::new();
    if !(1..=200).contains(&input.name.chars().count()) {
        problems.insert("name", "name_length");
    }
    if input.work_days.is_empty() || input.work_days.iter().any(|day| !(1..=7).contains(day)) {
        problems.insert("work_days", "work_days_invalid");
    }
    if !accounts::time_zone_exists(&mut tx, &input.time_zone).await? {
        problems.insert("time_zone", "time_zone_unknown");
    }
    check(problems)?;
    if !fields.is_empty() {
        repo::update_company(&mut tx, &input).await?;
        audit(&mut tx, viewer.user_id, "company.updated", None, &fields).await?;
    }
    let company = accounts::me(&mut tx, viewer.user_id).await?.company;
    tx.commit().await?;
    Ok(company)
}
