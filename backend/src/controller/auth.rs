use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
};

use super::http::{Address, COOKIE, Id, Json, ListQuery, Viewer, locale, token};
use crate::{
    App,
    model::{Page, auth::*},
    service::{self, Result},
};

/// Matches the lifetime the database gives a session.
const SESSION_SECONDS: u32 = 14 * 24 * 60 * 60;

fn cookie(app: &App, value: &str, max_age: u32) -> [(header::HeaderName, String); 1] {
    let secure = match app.config.url.starts_with("https://") {
        true => "; Secure",
        false => "",
    };
    let cookie =
        format!("{COOKIE}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}");
    [(header::SET_COOKIE, cookie)]
}

#[utoipa::path(get, path = "/api/setup", responses((status = 200, body = SetupState)))]
pub async fn setup_state(State(app): State<App>) -> Result<Json<SetupState>> {
    let needed = service::auth::setup_needed(&app.db).await?;
    let email = app.config.mail;
    Ok(Json(SetupState { needed, email }))
}

#[utoipa::path(post, path = "/api/setup", request_body = Setup, responses((status = 201, body = Me)))]
pub async fn setup(State(app): State<App>, Json(input): Json<Setup>) -> Result<impl IntoResponse> {
    let (me, token) = service::auth::setup(&app.db, input, locale()).await?;
    let cookie = cookie(&app, &token, SESSION_SECONDS);
    Ok((StatusCode::CREATED, cookie, Json(me)))
}

fn signed_in(app: &App, (me, token): (Me, String)) -> impl IntoResponse + use<> {
    (cookie(app, &token, SESSION_SECONDS), Json(me))
}

#[utoipa::path(post, path = "/api/auth/login", request_body = Credentials, responses((status = 200, body = Me)))]
pub async fn login(
    State(app): State<App>,
    Address(address): Address,
    Json(input): Json<Credentials>,
) -> Result<impl IntoResponse> {
    let session = service::auth::login(&app.db, &app.attempts, &address, input, locale()).await?;
    Ok(signed_in(&app, session))
}

#[utoipa::path(post, path = "/api/auth/forgot", request_body = Forgot, responses((status = 204)))]
pub async fn forgot(
    State(app): State<App>,
    Address(address): Address,
    Json(input): Json<Forgot>,
) -> Result<StatusCode> {
    service::auth::forgot(&app, &address, &input.email)?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/api/auth/password", request_body = PasswordChange, responses((status = 200, body = Me)))]
pub async fn password(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Json(input): Json<PasswordChange>,
) -> Result<impl IntoResponse> {
    let session = service::auth::change_password(&app, &viewer, input).await?;
    Ok(signed_in(&app, session))
}

#[utoipa::path(get, path = "/api/auth/tokens/{token}", params(("token" = String, Path)), responses((status = 200, body = Link)))]
pub async fn link(State(app): State<App>, Path(token): Path<String>) -> Result<Json<Link>> {
    Ok(Json(service::auth::link(&app.db, &token).await?))
}

#[utoipa::path(post, path = "/api/auth/tokens/{token}", params(("token" = String, Path)), request_body = NewPassword, responses((status = 200, body = Me)))]
pub async fn use_link(
    State(app): State<App>,
    Path(token): Path<String>,
    Json(input): Json<NewPassword>,
) -> Result<impl IntoResponse> {
    let session = service::auth::use_link(&app.db, &token, input).await?;
    Ok(signed_in(&app, session))
}

#[utoipa::path(get, path = "/api/users", params(ListQuery), responses((status = 200, body = Page<Account>)))]
pub async fn accounts(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Query(query): Query<ListQuery>,
) -> Result<Json<Page<Account>>> {
    let cursor = query.cursor.as_deref();
    Ok(Json(
        service::auth::accounts(&app.db, &viewer, cursor).await?,
    ))
}

#[utoipa::path(patch, path = "/api/users/{id}", params(("id" = uuid::Uuid, Path)), request_body = Access, responses((status = 204)))]
pub async fn set_access(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
    Json(input): Json<Access>,
) -> Result<StatusCode> {
    service::auth::set_access(&app, &viewer, id, input).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/api/auth/logout", responses((status = 204)))]
pub async fn logout(State(app): State<App>, headers: HeaderMap) -> Result<impl IntoResponse> {
    if let Some(token) = token(&headers) {
        service::auth::logout(&app.db, token).await?;
    }
    Ok((StatusCode::NO_CONTENT, cookie(&app, "", 0)))
}

#[utoipa::path(get, path = "/api/me", responses((status = 200, body = Me)))]
pub async fn me(State(app): State<App>, Viewer(viewer): Viewer) -> Result<Json<Me>> {
    Ok(Json(service::auth::me(&app.db, viewer.user_id).await?))
}

#[utoipa::path(patch, path = "/api/me", request_body = Preferences, responses((status = 200, body = Me)))]
pub async fn update_me(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Json(input): Json<Preferences>,
) -> Result<Json<Me>> {
    let me = service::auth::set_locale(&app.db, viewer.user_id, input.locale).await?;
    Ok(Json(me))
}
