use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct JobChange {
    pub id: Uuid,
    pub effective_on: String,
    pub department_id: Option<Uuid>,
    pub department: Option<String>,
    pub department_ar: Option<String>,
    pub position_id: Option<Uuid>,
    pub position: Option<String>,
    pub position_ar: Option<String>,
    pub manager_id: Option<Uuid>,
    /// The manager's name.
    pub manager: Option<String>,
    /// For HR only.
    pub note: Option<String>,
    /// The email of who recorded it; for HR only.
    pub recorded_by: Option<String>,
}

/// All three from that day on: one left out means none.
#[derive(Deserialize, ToSchema)]
pub struct JobChangeInput {
    pub effective_on: String,
    pub department_id: Option<Uuid>,
    pub position_id: Option<Uuid>,
    pub manager_id: Option<Uuid>,
    pub note: Option<String>,
}
