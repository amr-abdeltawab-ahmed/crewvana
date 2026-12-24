//! Leaving and erasure.
//!
//! Each holds the company row alone, so no leave, pay or job change runs beside it. The
//! accounts lock before it is the one `auth::set_access` takes.

use sqlx::PgConnection;
use uuid::Uuid;

use super::{
    Error, Problems, Result,
    access::{Action, Grant, Viewer, grant},
    check, date,
    events::{audit, audit_entity},
    jobs::{check_manager, unknown_choice},
    leave::restore_entitled,
    leave_requests::cut_after,
    payroll,
};
use crate::{
    App,
    model::employees::{EraseInput, LeavingInput},
    repository::{auth as accounts, leave, leave_requests, leaving as repo},
};

struct Locked {
    company: leave::Company,
    grant: Grant,
    person: repo::Leaver,
}

async fn lock(db: &mut PgConnection, viewer: &Viewer, employee: Uuid) -> Result<Locked> {
    accounts::lock_admins(db).await?;
    let company = leave::lock_company(db, true).await?;
    // Read again: another may just have ended this one's access or rights.
    let (is_admin, is_hr) = leave_requests::lock_actor(db, viewer.user_id)
        .await?
        .ok_or(Error::Unauthenticated)?;
    let viewer = Viewer {
        is_admin,
        is_hr,
        ..*viewer
    };
    let grant = grant(db, &viewer, Action::Offboard, employee).await?;
    let person = repo::leaver(db, &grant).await?;
    Ok(Locked {
        company,
        grant,
        person,
    })
}

/// Records, or changes, a last day.
pub async fn record(app: &App, viewer: &Viewer, id: Uuid, input: LeavingInput) -> Result<()> {
    let mut tx = app.db.begin().await?;
    let Locked {
        company,
        grant,
        person,
    } = lock(&mut tx, viewer, id).await?;
    let mut problems = Problems::new();
    let last = date(&mut problems, "last_day", &input.last_day);
    if last.is_some_and(|day| day < person.hire_date) {
        problems.insert("last_day", "date_before_hire");
    }
    let reports = repo::has_reports(&mut tx, &grant, company.today).await?;
    let manager = input.manager_id.filter(|_| reports);
    if reports && manager.is_none() {
        problems.insert("manager_id", "manager_required");
    }
    if manager == Some(id) {
        problems.insert("manager_id", "choice_unknown");
    }
    check(problems)?;
    let last = last.ok_or(Error::BadRequest)?;
    check_manager(&mut tx, manager).await?;
    if let Some(user) = person.user_id {
        match repo::others_stay(&mut tx, user).await? {
            (false, _) => return Err(Error::Conflict("last_admin")),
            (_, false) => return Err(Error::Conflict("last_hr")),
            _ => {}
        }
    }

    repo::set_last_day(&mut tx, &grant, Some(last)).await?;
    if let Some(manager) = manager {
        let moved = repo::move_reports(&mut tx, &grant, manager, company.today, viewer.user_id)
            .await
            .map_err(unknown_choice)?;
        for (change, employee) in moved {
            let event = "job_change.created";
            let who = Some(employee);
            audit_entity(&mut tx, viewer.user_id, event, who, change, &["manager_id"]).await?;
        }
    }
    let mut fields = vec!["last_day"];
    if let Some(user) = person.user_id.filter(|_| input.end_access) {
        repo::disable(&mut tx, user).await?;
        accounts::delete_sessions(&mut tx, user).await?;
        accounts::delete_tokens(&mut tx, user).await?;
        fields.push("disabled");
    }
    cut_after(&mut tx, app, viewer, &grant, last).await?;
    restore_entitled(&mut tx, &grant, person.hire_date, Some(last)).await?;
    payroll::correct(&mut tx, viewer.user_id, id).await?;
    audit(
        &mut tx,
        viewer.user_id,
        "leaving.recorded",
        Some(id),
        &fields,
    )
    .await?;
    Ok(tx.commit().await?)
}

/// Cancelled leave stays cancelled, moved reports stay moved and a disabled account stays
/// disabled.
pub async fn undo(app: &App, viewer: &Viewer, id: Uuid) -> Result<()> {
    let mut tx = app.db.begin().await?;
    let Locked { grant, person, .. } = lock(&mut tx, viewer, id).await?;
    if person.last_day.is_none() {
        return Err(Error::Conflict("not_leaving"));
    }
    repo::set_last_day(&mut tx, &grant, None).await?;
    restore_entitled(&mut tx, &grant, person.hire_date, None).await?;
    payroll::correct(&mut tx, viewer.user_id, id).await?;
    let event = "leaving.undone";
    audit(&mut tx, viewer.user_id, event, Some(id), &["last_day"]).await?;
    Ok(tx.commit().await?)
}

pub async fn erase(app: &App, viewer: &Viewer, id: Uuid, input: EraseInput) -> Result<()> {
    let mut tx = app.db.begin().await?;
    let Locked {
        company,
        grant,
        person,
    } = lock(&mut tx, viewer, id).await?;
    if person.last_day.is_none_or(|last| last >= company.today) {
        return Err(Error::Conflict("not_left"));
    }
    if input.confirm.trim() != person.full_name {
        return Err(Error::Invalid([("confirm", "confirm_mismatch")].into()));
    }
    repo::erase(&mut tx, &grant, &person).await?;
    audit(&mut tx, viewer.user_id, "employee.erased", Some(id), &[]).await?;
    Ok(tx.commit().await?)
}
