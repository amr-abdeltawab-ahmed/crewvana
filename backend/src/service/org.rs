//! Departments, positions and the org chart.

use std::collections::HashSet;

use sqlx::PgPool;
use uuid::Uuid;

use super::{
    Error, Problems, Result,
    access::{Action, Viewer, require},
    check,
    events::audit_entity,
    leave::name_problems,
};
use crate::{
    model::{employees::DirectoryEntry, org::*},
    repository::{employees, org as repo},
};

pub use repo::Kind;

pub async fn list(db: &PgPool, kind: Kind) -> Result<Vec<OrgUnit>> {
    Ok(repo::list(&mut *db.acquire().await?, kind).await?)
}

fn event(kind: Kind, verb: &str) -> String {
    let entity = match kind {
        Kind::Department => "department",
        Kind::Position => "position",
    };
    format!("{entity}.{verb}")
}

fn clean(mut input: OrgUnitInput) -> Result<OrgUnitInput> {
    let mut problems = Problems::new();
    name_problems(&mut problems, &mut input.name, &mut input.name_ar);
    check(problems)?;
    Ok(input)
}

pub async fn create(
    db: &PgPool,
    viewer: &Viewer,
    kind: Kind,
    input: OrgUnitInput,
) -> Result<OrgUnit> {
    require(viewer, Action::EditOrg)?;
    let input = clean(input)?;
    let mut tx = db.begin().await?;
    let unit = repo::insert(&mut tx, kind, &input).await?;
    audit_entity(
        &mut tx,
        viewer.user_id,
        &event(kind, "created"),
        None,
        unit.id,
        &[],
    )
    .await?;
    tx.commit().await?;
    Ok(unit)
}

pub async fn update(
    db: &PgPool,
    viewer: &Viewer,
    kind: Kind,
    id: Uuid,
    input: OrgUnitInput,
) -> Result<OrgUnit> {
    require(viewer, Action::EditOrg)?;
    let input = clean(input)?;
    let mut tx = db.begin().await?;
    let old = repo::lock(&mut tx, kind, id)
        .await?
        .ok_or(Error::NotFound)?;
    let fields: Vec<_> = [
        ("name", old.name != input.name),
        ("name_ar", old.name_ar != input.name_ar),
    ]
    .into_iter()
    .filter_map(|(name, differs)| differs.then_some(name))
    .collect();
    if fields.is_empty() {
        return Ok(old);
    }
    let unit = repo::update(&mut tx, kind, id, &input).await?;
    audit_entity(
        &mut tx,
        viewer.user_id,
        &event(kind, "updated"),
        None,
        id,
        &fields,
    )
    .await?;
    tx.commit().await?;
    Ok(unit)
}

pub async fn delete(db: &PgPool, viewer: &Viewer, kind: Kind, id: Uuid) -> Result<()> {
    require(viewer, Action::EditOrg)?;
    let mut tx = db.begin().await?;
    if !repo::delete(&mut tx, kind, id).await? {
        return Err(Error::NotFound);
    }
    audit_entity(
        &mut tx,
        viewer.user_id,
        &event(kind, "deleted"),
        None,
        id,
        &[],
    )
    .await?;
    Ok(tx.commit().await?)
}

/// Everyone who has not left. Whose manager is not among them is shown without one.
pub async fn chart(db: &PgPool) -> Result<Vec<DirectoryEntry>> {
    let mut people = employees::present(&mut *db.acquire().await?).await?;
    let present: HashSet<Uuid> = people.iter().map(|person| person.id).collect();
    for person in &mut people {
        if person.manager_id.is_some_and(|id| !present.contains(&id)) {
            (person.manager_id, person.manager) = (None, None);
        }
    }
    Ok(people)
}
