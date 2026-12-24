use axum::{
    extract::{Query, State},
    http::StatusCode,
};

use super::http::{Id, Json, Viewer};
use crate::{
    App,
    model::{Page, leave_requests::*},
    service::{Result, leave_requests as service},
};

#[utoipa::path(post, path = "/api/leave-requests/preview", request_body = LeaveInput, responses((status = 200, body = LeaveCost)))]
pub async fn preview_leave(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Json(input): Json<LeaveInput>,
) -> Result<Json<LeaveCost>> {
    Ok(Json(service::preview(&app, &viewer, input).await?))
}

#[utoipa::path(get, path = "/api/leave-requests", params(LeaveQuery), responses((status = 200, body = Page<LeaveRequest>)))]
pub async fn leave_requests(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Query(query): Query<LeaveQuery>,
) -> Result<Json<Page<LeaveRequest>>> {
    Ok(Json(service::list(&app.db, &viewer, query).await?))
}

#[utoipa::path(post, path = "/api/leave-requests", request_body = LeaveInput, responses((status = 201, body = LeaveRequest)))]
pub async fn create_leave_request(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Json(input): Json<LeaveInput>,
) -> Result<(StatusCode, Json<LeaveRequest>)> {
    let request = service::create(&app, &viewer, input).await?;
    Ok((StatusCode::CREATED, Json(request)))
}

#[utoipa::path(get, path = "/api/leave-requests/{id}", params(("id" = uuid::Uuid, Path)), responses((status = 200, body = LeaveRequest)))]
pub async fn leave_request(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
) -> Result<Json<LeaveRequest>> {
    Ok(Json(service::get(&app.db, &viewer, id).await?))
}

#[utoipa::path(post, path = "/api/leave-requests/{id}/approve", params(("id" = uuid::Uuid, Path)), request_body = DecisionInput, responses((status = 204)))]
pub async fn approve_leave(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
    Json(input): Json<DecisionInput>,
) -> Result<StatusCode> {
    service::change(&app, &viewer, id, "approved", input.note).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/api/leave-requests/{id}/reject", params(("id" = uuid::Uuid, Path)), request_body = DecisionInput, responses((status = 204)))]
pub async fn reject_leave(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
    Json(input): Json<DecisionInput>,
) -> Result<StatusCode> {
    service::change(&app, &viewer, id, "rejected", input.note).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/api/leave-requests/{id}/cancel", params(("id" = uuid::Uuid, Path)), responses((status = 204)))]
pub async fn cancel_leave(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
) -> Result<StatusCode> {
    service::change(&app, &viewer, id, "cancelled", None).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/api/leave-calendar", params(CalendarQuery), responses((status = 200, body = Vec<Away>)))]
pub async fn leave_calendar(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Query(query): Query<CalendarQuery>,
) -> Result<Json<Vec<Away>>> {
    Ok(Json(service::calendar(&app.db, &viewer, query).await?))
}
