//! What every request shares: language, cross-site protection, headers, errors, extractors.

use axum::{
    extract::{ConnectInfo, FromRequest, FromRequestParts, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header, request::Parts},
    middleware::Next,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::net::SocketAddr;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{
    App,
    model::Locale,
    service::{self, Error, access, i18n},
};

pub const COOKIE: &str = "crewvana_session";

tokio::task_local! {
    static LOCALE: Locale;
}

/// The language of this request.
pub fn locale() -> Locale {
    LOCALE.try_with(|locale| *locale).unwrap_or_default()
}

/// Refuses state changes sent by other sites, and sets the language and security headers.
pub async fn protect(request: Request, next: Next) -> Response {
    let headers = request.headers();
    let locale = i18n::from_header(text(headers, header::ACCEPT_LANGUAGE.as_str()));
    let safe = matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    );
    let api = request.uri().path().starts_with("/api/");
    let refused = !safe && cross_origin(headers);

    let mut response = LOCALE
        .scope(locale, async {
            match refused {
                true => Error::CrossOrigin.into_response(),
                false => next.run(request).await,
            }
        })
        .await;

    let headers = response.headers_mut();
    for (name, value) in [
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'self'; frame-ancestors 'none'; base-uri 'none'",
        ),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "same-origin"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    if api {
        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    response
}

fn text<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}

/// Browsers say where a request comes from, in `Sec-Fetch-Site` or else `Origin`.
/// A client that sends neither is not a browser and carries no one's cookie by accident.
fn cross_origin(headers: &HeaderMap) -> bool {
    if let Some(site) = text(headers, "sec-fetch-site") {
        return !matches!(site, "same-origin" | "none");
    }
    let Some(origin) = text(headers, "origin") else {
        return false;
    };
    let host = origin.split_once("://").map(|(_, host)| host);
    host.is_none() || host != text(headers, "host")
}

#[derive(Serialize, ToSchema)]
pub struct ErrorBody {
    pub error: ErrorDetail,
}

#[derive(Serialize, ToSchema)]
pub struct ErrorDetail {
    pub code: String,
    /// In the language of the request.
    pub message: String,
    /// Field name to message.
    pub fields: std::collections::BTreeMap<String, String>,
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, code) = match &self {
            Error::BadRequest => (StatusCode::BAD_REQUEST, "bad_request"),
            Error::Invalid(_) => (StatusCode::UNPROCESSABLE_ENTITY, "invalid"),
            Error::Unauthenticated => (StatusCode::UNAUTHORIZED, "unauthenticated"),
            Error::BadCredentials => (StatusCode::UNAUTHORIZED, "bad_credentials"),
            Error::CrossOrigin => (StatusCode::FORBIDDEN, "cross_origin"),
            Error::Forbidden => (StatusCode::FORBIDDEN, "forbidden"),
            Error::NotFound => (StatusCode::NOT_FOUND, "not_found"),
            Error::LinkInvalid => (StatusCode::NOT_FOUND, "link_invalid"),
            Error::Conflict(code) => (StatusCode::CONFLICT, *code),
            Error::Named(code, _) => (StatusCode::CONFLICT, *code),
            Error::TooManyAttempts => (StatusCode::TOO_MANY_REQUESTS, "too_many_attempts"),
            Error::Internal(error) => {
                tracing::error!("{error:#}");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal")
            }
        };
        let locale = locale();
        let say = |key: &str| i18n::t(locale, key).to_owned();
        let mut message = say(code);
        if let Error::Named(_, names) = &self {
            let comma = match locale {
                Locale::Ar => "، ",
                Locale::En => ", ",
            };
            message = message.replace("{names}", &names.join(comma));
        }
        let fields = match self {
            Error::Invalid(problems) => problems
                .into_iter()
                .map(|(field, key)| (field.to_owned(), say(key)))
                .collect(),
            _ => Default::default(),
        };
        let error = ErrorDetail {
            code: code.to_owned(),
            message,
            fields,
        };
        (status, axum::Json(ErrorBody { error })).into_response()
    }
}

/// A JSON body whose failures look like every other error.
pub struct Json<T>(pub T);

impl<T: DeserializeOwned, S: Send + Sync> FromRequest<S> for Json<T> {
    type Rejection = Error;

    async fn from_request(request: Request, state: &S) -> Result<Self, Error> {
        match axum::Json::<T>::from_request(request, state).await {
            Ok(body) => Ok(Self(body.0)),
            Err(_) => Err(Error::BadRequest),
        }
    }
}

impl<T: Serialize> IntoResponse for Json<T> {
    fn into_response(self) -> Response {
        axum::Json(self.0).into_response()
    }
}

/// The session token from the cookie.
pub fn token(headers: &HeaderMap) -> Option<&str> {
    text(headers, header::COOKIE.as_str())?
        .split(';')
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == COOKIE)
        .map(|(_, value)| value)
}

/// The signed-in account.
pub struct Viewer(pub access::Viewer);

impl FromRequestParts<App> for Viewer {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Error> {
        let token = token(&parts.headers).ok_or(Error::Unauthenticated)?;
        Ok(Self(service::auth::viewer(&app.db, token).await?))
    }
}

/// The id in the path. What is not an id names nothing.
pub struct Id(pub Uuid);

impl<S: Send + Sync> FromRequestParts<S> for Id {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Error> {
        match axum::extract::Path::<Uuid>::from_request_parts(parts, state).await {
            Ok(path) => Ok(Self(path.0)),
            Err(_) => Err(Error::NotFound),
        }
    }
}

/// Where the request comes from, for the limits on guessing.
pub struct Address(pub String);

impl FromRequestParts<App> for Address {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Error> {
        // Behind a trusted proxy, the address it added is the last one.
        let forwarded = parts
            .headers
            .get_all("x-forwarded-for")
            .iter()
            .next_back()
            .and_then(|value| value.to_str().ok())
            .filter(|_| app.config.trust_proxy)
            .and_then(|value| value.rsplit(',').next())
            .map(|address| address.trim().to_owned());
        let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>();
        Ok(Self(
            forwarded
                .or_else(|| peer.map(|peer| peer.0.ip().to_string()))
                .unwrap_or_default(),
        ))
    }
}

/// The query of a list.
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListQuery {
    pub search: Option<String>,
    pub cursor: Option<String>,
}

pub async fn not_found() -> Error {
    Error::NotFound
}

pub async fn health(State(app): State<App>) -> Result<&'static str, Error> {
    sqlx::query("SELECT 1").execute(&app.db).await?;
    Ok("ok")
}
