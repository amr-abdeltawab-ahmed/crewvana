use axum::{
    extract::{Query, State},
    http::StatusCode,
};

use super::http::{Id, Json, ListQuery, Viewer};
use crate::{
    App,
    model::{Page, employees::*},
    service::{self, Result, employees, leaving},
};

#[utoipa::path(get, path = "/api/employees", params(ListQuery), responses((status = 200, body = Page<DirectoryEntry>)))]
pub async fn list(
    State(app): State<App>,
    _: Viewer,
    Query(query): Query<ListQuery>,
) -> Result<Json<Page<DirectoryEntry>>> {
    let (search, cursor) = (query.search.as_deref(), query.cursor.as_deref());
    Ok(Json(employees::directory(&app.db, search, cursor).await?))
}

#[utoipa::path(post, path = "/api/employees", request_body = NewEmployee, responses((status = 201, body = Employee)))]
pub async fn create(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Json(input): Json<NewEmployee>,
) -> Result<(StatusCode, Json<Employee>)> {
    let employee = service::employees::create(&app, &viewer, input).await?;
    Ok((StatusCode::CREATED, Json(employee)))
}

#[utoipa::path(get, path = "/api/employees/{id}", params(("id" = uuid::Uuid, Path)), responses((status = 200, body = Employee)))]
pub async fn detail(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
) -> Result<Json<Employee>> {
    Ok(Json(employees::detail(&app, &viewer, id).await?))
}

#[utoipa::path(patch, path = "/api/employees/{id}", params(("id" = uuid::Uuid, Path)), request_body = EmployeeInput, responses((status = 200, body = Employee)))]
pub async fn update(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
    Json(input): Json<EmployeeInput>,
) -> Result<Json<Employee>> {
    Ok(Json(employees::update(&app, &viewer, id, input).await?))
}

#[utoipa::path(get, path = "/api/employees/{id}/private", params(("id" = uuid::Uuid, Path)), responses((status = 200, body = Private)))]
pub async fn private(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
) -> Result<Json<Private>> {
    Ok(Json(employees::private(&app, &viewer, id).await?))
}

#[utoipa::path(put, path = "/api/employees/{id}/private", params(("id" = uuid::Uuid, Path)), request_body = Private, responses((status = 200, body = Private)))]
pub async fn save_private(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
    Json(input): Json<Private>,
) -> Result<Json<Private>> {
    Ok(Json(
        employees::save_private(&app, &viewer, id, input).await?,
    ))
}

#[utoipa::path(get, path = "/api/employees/{id}/contracts", params(("id" = uuid::Uuid, Path)), responses((status = 200, body = Vec<Contract>)))]
pub async fn contracts(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
) -> Result<Json<Vec<Contract>>> {
    Ok(Json(employees::contracts(&app.db, &viewer, id).await?))
}

#[utoipa::path(post, path = "/api/employees/{id}/contracts", params(("id" = uuid::Uuid, Path)), request_body = ContractInput, responses((status = 204)))]
pub async fn add_contract(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
    Json(input): Json<ContractInput>,
) -> Result<StatusCode> {
    employees::add_contract(&app.db, &viewer, id, input).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(patch, path = "/api/contracts/{id}", params(("id" = uuid::Uuid, Path)), request_body = ContractInput, responses((status = 204)))]
pub async fn update_contract(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
    Json(input): Json<ContractInput>,
) -> Result<StatusCode> {
    employees::update_contract(&app.db, &viewer, id, input).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/api/employees/{id}/invite", params(("id" = uuid::Uuid, Path)), responses((status = 201, body = Invitation)))]
pub async fn invite(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
) -> Result<(StatusCode, Json<Invitation>)> {
    let invitation = employees::invite(&app, &viewer, id).await?;
    Ok((StatusCode::CREATED, Json(invitation)))
}

#[utoipa::path(post, path = "/api/employees/{id}/leaving", params(("id" = uuid::Uuid, Path)), request_body = LeavingInput, responses((status = 204)))]
pub async fn record_leaving(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
    Json(input): Json<LeavingInput>,
) -> Result<StatusCode> {
    leaving::record(&app, &viewer, id, input).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(delete, path = "/api/employees/{id}/leaving", params(("id" = uuid::Uuid, Path)), responses((status = 204)))]
pub async fn undo_leaving(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
) -> Result<StatusCode> {
    leaving::undo(&app, &viewer, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/api/employees/{id}/erase", params(("id" = uuid::Uuid, Path)), request_body = EraseInput, responses((status = 204)))]
pub async fn erase(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
    Json(input): Json<EraseInput>,
) -> Result<StatusCode> {
    leaving::erase(&app, &viewer, id, input).await?;
    Ok(StatusCode::NO_CONTENT)
}
