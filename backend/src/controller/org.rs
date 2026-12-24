use axum::{extract::State, http::StatusCode};

use super::http::{Id, Json, Viewer};
use crate::{
    App,
    model::{employees::DirectoryEntry, org::*},
    service::{
        Result,
        org::{self, Kind},
    },
};

#[utoipa::path(get, path = "/api/departments", responses((status = 200, body = Vec<OrgUnit>)))]
pub async fn departments(State(app): State<App>, _: Viewer) -> Result<Json<Vec<OrgUnit>>> {
    Ok(Json(org::list(&app.db, Kind::Department).await?))
}

#[utoipa::path(post, path = "/api/departments", request_body = OrgUnitInput, responses((status = 201, body = OrgUnit)))]
pub async fn create_department(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Json(input): Json<OrgUnitInput>,
) -> Result<(StatusCode, Json<OrgUnit>)> {
    let unit = org::create(&app.db, &viewer, Kind::Department, input).await?;
    Ok((StatusCode::CREATED, Json(unit)))
}

#[utoipa::path(patch, path = "/api/departments/{id}", params(("id" = uuid::Uuid, Path)), request_body = OrgUnitInput, responses((status = 200, body = OrgUnit)))]
pub async fn update_department(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
    Json(input): Json<OrgUnitInput>,
) -> Result<Json<OrgUnit>> {
    let unit = org::update(&app.db, &viewer, Kind::Department, id, input).await?;
    Ok(Json(unit))
}

#[utoipa::path(delete, path = "/api/departments/{id}", params(("id" = uuid::Uuid, Path)), responses((status = 204)))]
pub async fn delete_department(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
) -> Result<StatusCode> {
    org::delete(&app.db, &viewer, Kind::Department, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/api/positions", responses((status = 200, body = Vec<OrgUnit>)))]
pub async fn positions(State(app): State<App>, _: Viewer) -> Result<Json<Vec<OrgUnit>>> {
    Ok(Json(org::list(&app.db, Kind::Position).await?))
}

#[utoipa::path(post, path = "/api/positions", request_body = OrgUnitInput, responses((status = 201, body = OrgUnit)))]
pub async fn create_position(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Json(input): Json<OrgUnitInput>,
) -> Result<(StatusCode, Json<OrgUnit>)> {
    let unit = org::create(&app.db, &viewer, Kind::Position, input).await?;
    Ok((StatusCode::CREATED, Json(unit)))
}

#[utoipa::path(patch, path = "/api/positions/{id}", params(("id" = uuid::Uuid, Path)), request_body = OrgUnitInput, responses((status = 200, body = OrgUnit)))]
pub async fn update_position(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
    Json(input): Json<OrgUnitInput>,
) -> Result<Json<OrgUnit>> {
    let unit = org::update(&app.db, &viewer, Kind::Position, id, input).await?;
    Ok(Json(unit))
}

#[utoipa::path(delete, path = "/api/positions/{id}", params(("id" = uuid::Uuid, Path)), responses((status = 204)))]
pub async fn delete_position(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
) -> Result<StatusCode> {
    org::delete(&app.db, &viewer, Kind::Position, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The org chart: who has not left, and who they report to.
#[utoipa::path(get, path = "/api/org", responses((status = 200, body = Vec<DirectoryEntry>)))]
pub async fn chart(State(app): State<App>, _: Viewer) -> Result<Json<Vec<DirectoryEntry>>> {
    Ok(Json(org::chart(&app.db).await?))
}
