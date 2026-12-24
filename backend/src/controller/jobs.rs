use axum::{extract::State, http::StatusCode};

use super::http::{Id, Json, Viewer};
use crate::{
    App,
    model::jobs::*,
    service::{Result, jobs},
};

#[utoipa::path(get, path = "/api/employees/{id}/job-changes", params(("id" = uuid::Uuid, Path)), responses((status = 200, body = Vec<JobChange>)))]
pub async fn history(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
) -> Result<Json<Vec<JobChange>>> {
    Ok(Json(jobs::history(&app.db, &viewer, id).await?))
}

#[utoipa::path(post, path = "/api/employees/{id}/job-changes", params(("id" = uuid::Uuid, Path)), request_body = JobChangeInput, responses((status = 204)))]
pub async fn add(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
    Json(input): Json<JobChangeInput>,
) -> Result<StatusCode> {
    jobs::add(&app.db, &viewer, id, input).await?;
    Ok(StatusCode::NO_CONTENT)
}
