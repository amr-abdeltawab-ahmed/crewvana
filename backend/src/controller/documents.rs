use axum::{
    body::Body,
    extract::{Query, State, rejection::QueryRejection},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};

use super::http::{Id, Json, Viewer};
use crate::{
    App,
    model::documents::*,
    service::{Error, Result, documents},
};

#[utoipa::path(get, operation_id = "list_documents", path = "/api/employees/{id}/documents", params(("id" = uuid::Uuid, Path)), responses((status = 200, body = Vec<EmployeeDocument>)))]
pub async fn list(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
) -> Result<Json<Vec<EmployeeDocument>>> {
    Ok(Json(documents::list(&app.db, &viewer, id).await?))
}

#[utoipa::path(post, operation_id = "add_document", path = "/api/employees/{id}/documents", params(("id" = uuid::Uuid, Path), NewDocument), request_body(content = Vec<u8>, content_type = "application/octet-stream"), responses((status = 201, body = EmployeeDocument)))]
pub async fn add(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
    query: std::result::Result<Query<NewDocument>, QueryRejection>,
    body: Body,
) -> Result<(StatusCode, Json<EmployeeDocument>)> {
    let Query(input) = query.map_err(|_| Error::BadRequest)?;
    let document = documents::add(&app.db, &viewer, id, input, body).await?;
    Ok((StatusCode::CREATED, Json(document)))
}

/// The file, always to be saved and never shown by the browser in this site's name.
#[utoipa::path(get, path = "/api/documents/{id}", params(("id" = uuid::Uuid, Path)), responses((status = 200, body = Vec<u8>, content_type = "application/octet-stream")))]
pub async fn download(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
) -> Result<Response> {
    let file = documents::download(&app.db, &viewer, id).await?;
    let headers = [
        (header::CONTENT_DISPOSITION, attachment(&file.name)),
        (header::CONTENT_TYPE, file.content_type),
    ];
    Ok((headers, file.content).into_response())
}

/// The name in full as RFC 8187 writes it, and a plain one for what cannot read that.
fn attachment(name: &str) -> String {
    let extension = name.rsplit('.').next().unwrap_or_default();
    let encoded: String = name
        .bytes()
        .map(|b| match b {
            b'.' | b'-' | b'_' => char::from(b).to_string(),
            _ if b.is_ascii_alphanumeric() => char::from(b).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    format!("attachment; filename=\"document.{extension}\"; filename*=UTF-8''{encoded}")
}

#[utoipa::path(delete, path = "/api/documents/{id}", params(("id" = uuid::Uuid, Path)), responses((status = 204)))]
pub async fn delete(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
) -> Result<StatusCode> {
    documents::delete(&app.db, &viewer, id).await?;
    Ok(StatusCode::NO_CONTENT)
}
