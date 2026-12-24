use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

/// What is known about a file, without the file.
#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct EmployeeDocument {
    pub id: Uuid,
    /// contract, identity, medical or other.
    pub category: String,
    pub name: String,
    pub content_type: String,
    pub size: i32,
    /// Whether the person sees it; they always see medical ones.
    pub shared: bool,
    /// The leave request a certificate is for.
    pub leave_request_id: Option<Uuid>,
    /// UTC, RFC 3339.
    pub created_at: String,
}

/// Said in the query, as the body is the file itself.
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct NewDocument {
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub shared: bool,
    /// One of the same person's requests.
    pub leave_request_id: Option<Uuid>,
}

pub struct File {
    pub name: String,
    pub content_type: String,
    pub content: Vec<u8>,
}
