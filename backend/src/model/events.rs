use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// Who did what. Field names only, never their values.
#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct AuditEntry {
    pub id: i64,
    /// UTC, RFC 3339.
    pub at: String,
    pub actor: Option<String>,
    pub action: String,
    pub employee_id: Option<Uuid>,
    pub employee: Option<String>,
    pub fields: Vec<String>,
}

/// One thing that happened. The reader's language words `kind` with the values.
#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Notification {
    pub id: Uuid,
    pub kind: String,
    /// The page it is about.
    pub link: String,
    pub name: Option<String>,
    pub start: Option<String>,
    pub end: Option<String>,
    pub email: Option<String>,
    /// YYYY-MM.
    pub month: Option<String>,
    pub read: bool,
    /// UTC, RFC 3339.
    pub at: String,
}

/// The newest ones; `unread` counts all.
#[derive(Serialize, ToSchema)]
pub struct Notifications {
    pub unread: i64,
    pub items: Vec<Notification>,
}

#[derive(Deserialize, ToSchema)]
pub struct ReadInput {
    pub id: Uuid,
    /// Also everything before it.
    #[serde(default)]
    pub and_older: bool,
}

#[derive(Clone, sqlx::FromRow)]
pub struct Email {
    pub id: Uuid,
    pub to_address: String,
    pub subject: String,
    pub body: String,
    pub attempts: i32,
}
