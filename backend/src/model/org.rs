use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// A department or a position.
#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct OrgUnit {
    pub id: Uuid,
    pub name: String,
    pub name_ar: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct OrgUnitInput {
    pub name: String,
    pub name_ar: Option<String>,
}
