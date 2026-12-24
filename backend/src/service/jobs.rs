//! Job changes: the only way department, position and manager change after joining.

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{
    Error, Problems, Result,
    access::{Action, Viewer, grant},
    check, date,
    events::audit_entity,
    payroll,
};
use crate::{model::jobs::*, repository::jobs as repo};

/// A department, position or manager that does not exist.
pub fn unknown_choice(error: sqlx::Error) -> Error {
    let constraint = error.as_database_error().and_then(|e| e.constraint());
    let field = match constraint {
        Some("employees_department_id_fkey" | "job_changes_department_id_fkey") => "department_id",
        Some("employees_position_id_fkey" | "job_changes_position_id_fkey") => "position_id",
        Some("employees_manager_id_fkey" | "job_changes_manager_id_fkey") => "manager_id",
        _ => return error.into(),
    };
    Error::Invalid([(field, "choice_unknown")].into())
}

/// Someone who has left, or is leaving, takes no reports.
pub async fn check_manager(db: &mut PgConnection, manager: Option<Uuid>) -> Result<()> {
    match manager {
        Some(manager) if repo::is_leaving(db, manager).await? => {
            Err(Error::Invalid([("manager_id", "manager_left")].into()))
        }
        _ => Ok(()),
    }
}

pub async fn history(db: &PgPool, viewer: &Viewer, employee: Uuid) -> Result<Vec<JobChange>> {
    let db = &mut *db.acquire().await?;
    let grant = grant(db, viewer, Action::ViewJobs, employee).await?;
    let mut rows = repo::history(db, &grant).await?;
    if !viewer.is_hr {
        for row in &mut rows {
            (row.note, row.recorded_by) = (None, None);
        }
    }
    Ok(rows)
}

/// A change dated before a later one only fills in the history: the record keeps what the
/// newest one says. Of two on the same day, the one recorded later counts.
pub async fn add(
    db: &PgPool,
    viewer: &Viewer,
    employee: Uuid,
    mut input: JobChangeInput,
) -> Result<()> {
    let mut tx = db.begin().await?;
    // A leaving moves reports and ends jobs: not beside this.
    payroll::hold(&mut tx).await?;
    let grant = grant(&mut tx, viewer, Action::EditJobs, employee).await?;
    let old = repo::lock(&mut tx, &grant).await?;
    input.note = input
        .note
        .map(|note| note.trim().to_owned())
        .filter(|note| !note.is_empty());

    let mut problems = Problems::new();
    let effective = date(&mut problems, "effective_on", &input.effective_on);
    if effective.is_some_and(|day| day > old.today) {
        problems.insert("effective_on", "date_in_future");
    }
    if effective.is_some_and(|day| day < old.hire_date) {
        problems.insert("effective_on", "date_before_hire");
    }
    if effective
        .zip(old.last_day)
        .is_some_and(|(day, last)| day > last)
    {
        problems.insert("effective_on", "date_after_last_day");
    }
    if input.note.as_ref().is_some_and(|n| n.chars().count() > 500) {
        problems.insert("note", "too_long");
    }
    check(problems)?;
    let effective = effective.ok_or(Error::BadRequest)?;
    check_manager(&mut tx, input.manager_id).await?;

    let change = repo::insert(&mut tx, &grant, &input, effective, viewer.user_id)
        .await
        .map_err(unknown_choice)?;
    repo::apply(&mut tx, &grant).await?;
    // Field names only; the note stays out of the log.
    let fields: Vec<_> = [
        ("department_id", old.department_id != input.department_id),
        ("position_id", old.position_id != input.position_id),
        ("manager_id", old.manager_id != input.manager_id),
    ]
    .into_iter()
    .filter_map(|(name, differs)| differs.then_some(name))
    .collect();
    audit_entity(
        &mut tx,
        viewer.user_id,
        "job_change.created",
        Some(employee),
        change,
        &fields,
    )
    .await?;
    Ok(tx.commit().await?)
}
