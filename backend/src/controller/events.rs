use axum::{
    extract::{Query, State},
    http::StatusCode,
};

use super::http::{Json, ListQuery, Viewer};
use crate::{
    App,
    model::{Page, events::*},
    service::{self, Result},
};

#[utoipa::path(get, path = "/api/audit", params(ListQuery), responses((status = 200, body = Page<AuditEntry>)))]
pub async fn audit(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Query(query): Query<ListQuery>,
) -> Result<Json<Page<AuditEntry>>> {
    let cursor = query.cursor.as_deref();
    Ok(Json(
        service::events::audit_page(&app.db, &viewer, cursor).await?,
    ))
}

#[utoipa::path(get, path = "/api/notifications", responses((status = 200, body = Notifications)))]
pub async fn notifications(
    State(app): State<App>,
    Viewer(viewer): Viewer,
) -> Result<Json<Notifications>> {
    Ok(Json(
        service::events::notifications(&app.db, &viewer).await?,
    ))
}

#[utoipa::path(post, path = "/api/notifications/read", request_body = ReadInput, responses((status = 204)))]
pub async fn read_notifications(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Json(input): Json<ReadInput>,
) -> Result<StatusCode> {
    service::events::mark_read(&app.db, &viewer, input).await?;
    Ok(StatusCode::NO_CONTENT)
}
