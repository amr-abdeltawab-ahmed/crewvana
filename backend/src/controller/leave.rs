use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
};

use super::http::{Id, Json, Viewer};
use crate::{
    App,
    model::{auth::Company, leave::*},
    service::{Result, leave},
};

#[utoipa::path(get, path = "/api/leave-types", responses((status = 200, body = Vec<LeaveType>)))]
pub async fn leave_types(State(app): State<App>, _: Viewer) -> Result<Json<Vec<LeaveType>>> {
    Ok(Json(leave::types(&app.db).await?))
}

#[utoipa::path(post, path = "/api/leave-types", request_body = LeaveTypeInput, responses((status = 201, body = LeaveType)))]
pub async fn create_leave_type(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Json(input): Json<LeaveTypeInput>,
) -> Result<(StatusCode, Json<LeaveType>)> {
    let kind = leave::save_type(&app.db, &viewer, None, input).await?;
    Ok((StatusCode::CREATED, Json(kind)))
}

#[utoipa::path(patch, path = "/api/leave-types/{id}", params(("id" = uuid::Uuid, Path)), request_body = LeaveTypeInput, responses((status = 200, body = LeaveType)))]
pub async fn update_leave_type(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
    Json(input): Json<LeaveTypeInput>,
) -> Result<Json<LeaveType>> {
    let kind = leave::save_type(&app.db, &viewer, Some(id), input).await?;
    Ok(Json(kind))
}

#[utoipa::path(get, path = "/api/holidays", params(YearQuery), responses((status = 200, body = Vec<Holiday>)))]
pub async fn holidays(
    State(app): State<App>,
    _: Viewer,
    Query(query): Query<YearQuery>,
) -> Result<Json<Vec<Holiday>>> {
    Ok(Json(leave::holidays(&app.db, query.year).await?))
}

#[utoipa::path(post, path = "/api/holidays", request_body = Holiday, responses((status = 201, body = Holiday)))]
pub async fn add_holiday(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Json(input): Json<Holiday>,
) -> Result<(StatusCode, Json<Holiday>)> {
    let holiday = leave::add_holiday(&app, &viewer, input).await?;
    Ok((StatusCode::CREATED, Json(holiday)))
}

#[utoipa::path(delete, path = "/api/holidays/{day}", params(("day" = String, Path)), responses((status = 204)))]
pub async fn delete_holiday(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Path(day): Path<String>,
) -> Result<StatusCode> {
    leave::delete_holiday(&app, &viewer, &day).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(put, path = "/api/company", request_body = CompanyInput, responses((status = 200, body = Company)))]
pub async fn update_company(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Json(input): Json<CompanyInput>,
) -> Result<Json<Company>> {
    Ok(Json(leave::update_company(&app.db, &viewer, input).await?))
}

#[utoipa::path(get, path = "/api/employees/{id}/balances", params(("id" = uuid::Uuid, Path), YearQuery), responses((status = 200, body = Vec<Balance>)))]
pub async fn balances(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
    Query(query): Query<YearQuery>,
) -> Result<Json<Vec<Balance>>> {
    Ok(Json(
        leave::balances(&app.db, &viewer, id, query.year).await?,
    ))
}

#[utoipa::path(post, path = "/api/employees/{id}/balances/adjust", params(("id" = uuid::Uuid, Path)), request_body = AdjustmentInput, responses((status = 204)))]
pub async fn adjust_balance(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
    Json(input): Json<AdjustmentInput>,
) -> Result<StatusCode> {
    leave::adjust(&app.db, &viewer, id, input).await?;
    Ok(StatusCode::NO_CONTENT)
}
