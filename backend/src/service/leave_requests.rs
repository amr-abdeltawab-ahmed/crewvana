//! Leave requests: filing, deciding, cancelling and who sees what.
//!
//! Every write locks the company row, the actor's account and the requester's record, in that
//! order, then balance rows. What was read after those locks cannot change under it.

use std::collections::{HashMap, hash_map::Entry};

use sqlx::{PgConnection, PgPool};
use time::{Date, Duration};
use uuid::Uuid;

use super::payroll;

use super::{
    Error, Problems, Result,
    access::{
        Action, Grant, Relation, Viewer, allowed,
        approvers::{Approvers, approvers},
        grant,
    },
    check, date,
    events::{Recipient, audit_entity, recipient, tell},
    leave::{Move, move_days, open_balance},
    leave_rules::{Span, accrued_by, can_book, request_cost},
};
use crate::{
    App,
    model::{PAGE, Page, leave_requests::*},
    repository::{leave, leave_requests as repo},
};

/// How far back one files one's own sickness.
const DAYS_BACK: i64 = 30;

/// Takes the locks, and reads the actor's rights again: they may have just changed.
async fn lock(
    db: &mut PgConnection,
    viewer: &Viewer,
    employee: Uuid,
) -> Result<(leave::Company, Viewer, repo::Requester)> {
    let company = leave::lock_company(db, false).await?;
    let (is_admin, is_hr) = repo::lock_actor(db, viewer.user_id)
        .await?
        .ok_or(Error::Unauthenticated)?;
    let person = repo::lock_requester(db, employee)
        .await?
        .ok_or(Error::NotFound)?;
    let viewer = Viewer {
        is_admin,
        is_hr,
        ..*viewer
    };
    Ok((company, viewer, person))
}

/// HR's rights over dates: for their own leave only when there is no other HR.
fn as_hr(viewer: &Viewer, own: bool) -> bool {
    let relation = if own { Relation::Own } else { Relation::Other };
    allowed(viewer, relation, Action::AdjustBalance)
}

fn trimmed(note: Option<String>, field: &'static str, problems: &mut Problems) -> Option<String> {
    let note = note
        .map(|note| note.trim().to_owned())
        .filter(|note| !note.is_empty());
    if note.as_ref().is_some_and(|n| n.chars().count() > 500) {
        problems.insert(field, "too_long");
    }
    note
}

/// The approvers to tell, without whoever did it.
fn others(approvers: &Approvers, actor: Uuid) -> Vec<Recipient<'_>> {
    let told = approvers.told().into_iter();
    told.filter(|p| p.user_id != actor)
        .map(|p| (p.user_id, p.email.as_str(), p.locale))
        .collect()
}

/// Everything that filing does; a preview rolls it back.
async fn file(
    db: &mut PgConnection,
    app: &App,
    viewer: &Viewer,
    input: LeaveInput,
) -> Result<(Uuid, i32)> {
    let employee = input
        .employee_id
        .or(viewer.employee_id)
        .ok_or(Error::NotFound)?;
    let (company, viewer, person) = lock(db, viewer, employee).await?;
    let grant = grant(db, &viewer, Action::RequestLeave, employee).await?;
    let today = company.today;

    let mut problems = Problems::new();
    let start = date(&mut problems, "start_date", &input.start_date);
    let end = date(&mut problems, "end_date", &input.end_date);
    let note = trimmed(input.private_note, "private_note", &mut problems);
    let types = leave::types(db).await?;
    let kind = types
        .iter()
        .find(|kind| kind.id == input.leave_type_id && !kind.archived);
    if kind.is_none() {
        problems.insert("leave_type_id", "choice_unknown");
    }
    if let (Some(start), Some(end)) = (start, end) {
        if end < start {
            problems.insert("end_date", "end_before_start");
        } else if start.year() != end.year() {
            problems.insert("end_date", "two_years");
        }
        let too_old = match as_hr(&viewer, grant.own()) {
            true => start.year() < today.year() - 1,
            false => start < today - Duration::days(DAYS_BACK),
        };
        if too_old {
            problems.insert("start_date", "too_far_back");
        }
        if start < person.hire_date {
            problems.insert("start_date", "date_before_hire");
        }
        if person.last_day.is_some_and(|last| end > last) {
            problems.insert("end_date", "date_after_last_day");
        }
        if start.year() > today.year() + 1 {
            problems.insert("start_date", "year_invalid");
        }
    }
    check(problems)?;
    let (Some(start), Some(end), Some(kind)) = (start, end, kind) else {
        return Err(Error::BadRequest);
    };

    let span = Span {
        start,
        end,
        starts_midday: input.starts_midday,
        ends_midday: input.ends_midday,
    };
    let holidays = leave::holiday_days(db, start, end).await?;
    let cost = request_cost(span, &company.work_days, &holidays)
        .ok_or_else(|| Error::Invalid([("end_date", "no_work_days")].into()))?;
    let approvers = approvers(db, employee).await?;
    let alone = grant.own() && viewer.is_hr && approvers.nobody();

    if kind.tracks_balance {
        let year = start.year();
        let first = company.first_leave_year;
        open_balance(db, &viewer, &grant, kind, first, year)
            .await?
            .ok_or_else(|| Error::Invalid([("start_date", "year_invalid")].into()))?;
        let row = leave::balances(db, &grant, year)
            .await?
            .into_iter()
            .find(|row| row.leave_type_id == kind.id)
            .ok_or_else(|| anyhow::anyhow!("no balance row for {year}"))?;
        let booked = repo::booked(db, &grant, kind.id, year).await?;
        let available_by = |day: Date| {
            let c = row.counts;
            let hired = person.hire_date;
            let last = person.last_day;
            accrued_by(row.monthly, row.annual, c.entitled, year, hired, last, day)
                + c.carried
                + c.adjusted
        };
        let by = match alone {
            true => Move {
                taken: cost,
                ..Move::default()
            },
            false => Move {
                pending: cost,
                ..Move::default()
            },
        };
        if !can_book(&booked, (start, cost), today, available_by)
            || !move_days(db, &grant, kind.id, year, by).await?
        {
            return Err(Error::Conflict("not_enough_leave"));
        }
    }

    let new = repo::New {
        kind: kind.id,
        span,
        half_days: cost,
        work_days: &company.work_days,
        approved: alone,
        note: note.as_deref().filter(|_| grant.own()),
        by: viewer.user_id,
    };
    let id = repo::insert(db, &grant, &new).await?;
    if alone {
        payroll::correct(db, viewer.user_id, employee).await?;
    }
    let fields: &[&str] = if alone { &["self"] } else { &[] };
    let event = "leave_request.created";
    audit_entity(db, viewer.user_id, event, Some(employee), id, fields).await?;
    let (start, end) = (start.to_string(), end.to_string());
    let name = person.full_name.as_str();
    let values = [("name", name), ("start", &start), ("end", &end)];
    if !alone {
        let to = others(&approvers, viewer.user_id);
        tell(db, app, "leave_asked", "/leave", &to, &values).await?;
    }
    // HR filed it for someone else.
    if !grant.own() {
        let email = person.email.as_deref();
        let to = recipient(person.user_id, email, person.locale, viewer.user_id);
        tell(db, app, "leave_filed", "/leave", to.as_slice(), &values).await?;
    }
    Ok((id, cost))
}

pub async fn preview(app: &App, viewer: &Viewer, input: LeaveInput) -> Result<LeaveCost> {
    let mut tx = app.db.begin().await?;
    let (_, half_days) = file(&mut tx, app, viewer, input).await?;
    tx.rollback().await?;
    Ok(LeaveCost { half_days })
}

pub async fn create(app: &App, viewer: &Viewer, input: LeaveInput) -> Result<LeaveRequest> {
    let mut tx = app.db.begin().await?;
    let (id, _) = file(&mut tx, app, viewer, input).await?;
    tx.commit().await?;
    get(&app.db, viewer, id).await
}

/// HR and the person see all. A manager sees dates and, unless confidential, the type. Who
/// decides sees the request while it waits, an admin among them its dates only.
fn visible(request: &LeaveRequest, viewer: &Viewer, approvers: &Approvers) -> bool {
    viewer.is_hr
        || viewer.employee_id == Some(request.employee_id)
        || approvers.depth(viewer.user_id) == Some(1)
        || (request.status == "pending" && approvers.may(viewer.user_id))
        || request.decided_by == Some(viewer.user_id)
}

fn may_cancel(request: &LeaveRequest, viewer: &Viewer, today: Date) -> Result<()> {
    if !["pending", "approved"].contains(&request.status.as_str()) {
        return Err(Error::Conflict("already_decided"));
    }
    let own = viewer.employee_id == Some(request.employee_id);
    if as_hr(viewer, own) {
        return match request.first_day.year() >= today.year() - 1 {
            true => Ok(()),
            false => Err(Error::Conflict("too_far_back")),
        };
    }
    if !own {
        return Err(Error::Forbidden);
    }
    match request.status == "approved" && request.first_day <= today {
        true => Err(Error::Conflict("leave_started")),
        false => Ok(()),
    }
}

/// What of these the viewer may know.
async fn present(
    db: &mut PgConnection,
    viewer: &Viewer,
    rows: Vec<LeaveRequest>,
) -> Result<Vec<LeaveRequest>> {
    let today = leave::lock_company(db, false).await?.today;
    let mut known = HashMap::new();
    let mut shown = Vec::new();
    for mut row in rows {
        let approvers = match known.entry(row.employee_id) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(approvers(db, row.employee_id).await?),
        };
        if !visible(&row, viewer, approvers) {
            continue;
        }
        let full = viewer.is_hr || viewer.employee_id == Some(row.employee_id);
        row.may_decide = row.status == "pending" && approvers.may(viewer.user_id);
        row.may_cancel = may_cancel(&row, viewer, today).is_ok();
        if !full {
            row.private_note = None;
            if row.confidential || approvers.depth(viewer.user_id).is_none() {
                row.leave_type_id = None;
                row.leave_type = None;
                row.leave_type_ar = None;
                row.decision_note = None;
            }
        }
        shown.push(row);
    }
    Ok(shown)
}

pub async fn get(db: &PgPool, viewer: &Viewer, id: Uuid) -> Result<LeaveRequest> {
    let mut tx = db.begin().await?;
    let row = repo::get(&mut tx, id).await?.ok_or(Error::NotFound)?;
    let mut shown = present(&mut tx, viewer, vec![row]).await?;
    shown.pop().ok_or(Error::NotFound)
}

pub async fn list(db: &PgPool, viewer: &Viewer, query: LeaveQuery) -> Result<Page<LeaveRequest>> {
    let mut tx = db.begin().await?;
    let none = Page {
        items: Vec::new(),
        next: None,
    };
    if query.view.as_deref() == Some("approvals") {
        let rows = repo::pending(&mut tx).await?;
        let mut items = present(&mut tx, viewer, rows).await?;
        items.retain(|row| row.may_decide);
        return Ok(Page { items, ..none });
    }
    let Some(employee) = query.employee_id.or(viewer.employee_id) else {
        return Ok(none);
    };
    // Dates and status are read by the same people as balances.
    let grant = grant(&mut tx, viewer, Action::ViewBalances, employee).await?;
    let after = query.cursor.and_then(|c| c.parse().ok());
    let rows = repo::history(&mut tx, &grant, after, PAGE as i64 + 1).await?;
    let rows = present(&mut tx, viewer, rows).await?;
    Ok(Page::of(rows, |row| row.id.to_string()))
}

/// Leave after a last day: what starts after it is cancelled, what runs over it ends on it.
/// The company row must be held alone; the caller corrects the pay.
pub async fn cut_after(
    db: &mut PgConnection,
    app: &App,
    viewer: &Viewer,
    grant: &Grant,
    last: Date,
) -> Result<()> {
    for request in leave::requests_after(db, grant, last).await? {
        let holidays = leave::holiday_days(db, request.start_date, last).await?;
        let span = Span {
            start: request.start_date,
            end: last,
            starts_midday: request.starts_midday,
            ends_midday: false,
        };
        let cost = (request.start_date <= last)
            .then(|| request_cost(span, &request.work_days, &holidays))
            .flatten();
        if request.tracks_balance {
            let change = cost.unwrap_or(0) - request.half_days;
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
            if !move_days(db, grant, request.leave_type_id, year, by).await? {
                return Err(Error::Conflict("balance_too_low"));
            }
        }
        leave::cut(db, request.id, last, cost).await?;
        let (event, kind, end) = match cost {
            Some(_) => ("leave_request.recounted", "leave_recounted", last),
            None => (
                "leave_request.cancelled",
                "leave_cancelled",
                request.end_date,
            ),
        };
        let employee = Some(grant.employee());
        audit_entity(db, viewer.user_id, event, employee, request.id, &[]).await?;
        let email = request.email.as_deref();
        let to = recipient(request.user_id, email, request.locale, viewer.user_id);
        let (start, end) = (request.start_date.to_string(), end.to_string());
        let values = [("start", start.as_str()), ("end", &end)];
        tell(db, app, kind, "/leave", to.as_slice(), &values).await?;
    }
    Ok(())
}

/// Approves, rejects or cancels: `to` is the new status.
pub async fn change(
    app: &App,
    viewer: &Viewer,
    id: Uuid,
    to: &'static str,
    note: Option<String>,
) -> Result<()> {
    let mut tx = app.db.begin().await?;
    let employee = repo::owner(&mut tx, id).await?.ok_or(Error::NotFound)?;
    let (company, viewer, person) = lock(&mut tx, viewer, employee).await?;
    let request = repo::get(&mut tx, id).await?.ok_or(Error::NotFound)?;
    let approvers = approvers(&mut tx, employee).await?;
    // Who may decide knows of the request also after someone else has, and is told so.
    let decides = to != "cancelled" && approvers.may(viewer.user_id);
    if !decides && !visible(&request, &viewer, &approvers) {
        return Err(Error::NotFound);
    }
    match to {
        "cancelled" => may_cancel(&request, &viewer, company.today)?,
        _ if !approvers.may(viewer.user_id) => return Err(Error::Forbidden),
        _ if request.status != "pending" => return Err(Error::Conflict("already_decided")),
        _ => {}
    }
    let mut problems = Problems::new();
    let note = trimmed(note, "note", &mut problems);
    check(problems)?;

    if request.tracks_balance {
        let grant = match to {
            "cancelled" => grant(&mut tx, &viewer, Action::ViewBalances, employee).await?,
            _ => approvers.grant(viewer.user_id).ok_or(Error::Forbidden)?,
        };
        let n = request.half_days;
        let mut by = Move::default();
        match request.status.as_str() {
            "pending" => by.pending = -n,
            _ => by.taken = -n,
        }
        if to == "approved" {
            by.taken = n;
        }
        let year = request.first_day.year();
        if !move_days(&mut tx, &grant, request.kind, year, by).await? {
            return Err(Error::Conflict("balance_too_low"));
        }
    }
    let note = note.as_deref();
    if !repo::set_status(&mut tx, id, &request.status, to, note, viewer.user_id).await? {
        return Err(Error::Conflict("already_decided"));
    }
    if to == "approved" || request.status == "approved" {
        payroll::correct(&mut tx, viewer.user_id, employee).await?;
    }
    let event = format!("leave_request.{to}");
    audit_entity(&mut tx, viewer.user_id, &event, Some(employee), id, &[]).await?;

    let own = viewer.employee_id == Some(employee);
    let (kind, told) = match (to, own) {
        ("cancelled", true) => (
            String::from("leave_withdrawn"),
            others(&approvers, viewer.user_id),
        ),
        _ => {
            let email = person.email.as_deref();
            let one = recipient(person.user_id, email, person.locale, viewer.user_id);
            (format!("leave_{to}"), one.into_iter().collect())
        }
    };
    let values = [
        ("name", person.full_name.as_str()),
        ("start", &request.start_date),
        ("end", &request.end_date),
    ];
    tell(&mut tx, app, &kind, "/leave", &told, &values).await?;
    Ok(tx.commit().await?)
}

pub async fn calendar(db: &PgPool, viewer: &Viewer, query: CalendarQuery) -> Result<Vec<Away>> {
    let mut problems = Problems::new();
    let from = date(&mut problems, "from", &query.from);
    let to = date(&mut problems, "to", &query.to);
    if let (Some(from), Some(to)) = (from, to) {
        if to < from {
            problems.insert("to", "end_before_start");
        } else if (to - from).whole_days() > 366 {
            problems.insert("to", "range_too_long");
        }
    }
    check(problems)?;
    let (Some(from), Some(to)) = (from, to) else {
        return Err(Error::BadRequest);
    };
    let db = &mut *db.acquire().await?;
    Ok(repo::calendar(db, from, to, viewer.employee_id, viewer.is_hr).await?)
}
