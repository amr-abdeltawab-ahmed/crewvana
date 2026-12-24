//! Dates are YYYY-MM-DD strings, amounts half days.

use serde::{Deserialize, Serialize};
use time::Date;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

/// A request as far as the viewer may know it: what is hidden from them is null.
#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct LeaveRequest {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub employee: String,
    pub leave_type_id: Option<Uuid>,
    pub leave_type: Option<String>,
    pub leave_type_ar: Option<String>,
    pub start_date: String,
    pub end_date: String,
    pub starts_midday: bool,
    pub ends_midday: bool,
    pub half_days: i32,
    /// pending, approved, rejected or cancelled.
    pub status: String,
    pub private_note: Option<String>,
    pub decision_note: Option<String>,
    #[sqlx(default)]
    pub may_decide: bool,
    #[sqlx(default)]
    pub may_cancel: bool,
    #[serde(skip)]
    pub kind: Uuid,
    #[serde(skip)]
    pub tracks_balance: bool,
    #[serde(skip)]
    pub confidential: bool,
    #[serde(skip)]
    pub first_day: Date,
    #[serde(skip)]
    pub decided_by: Option<Uuid>,
}

#[derive(Deserialize, ToSchema)]
pub struct LeaveInput {
    /// Oneself if left out; only HR names someone else.
    pub employee_id: Option<Uuid>,
    pub leave_type_id: Uuid,
    pub start_date: String,
    pub end_date: String,
    #[serde(default)]
    pub starts_midday: bool,
    #[serde(default)]
    pub ends_midday: bool,
    /// Kept only on one's own request.
    pub private_note: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct LeaveCost {
    pub half_days: i32,
}

#[derive(Deserialize, ToSchema)]
pub struct DecisionInput {
    pub note: Option<String>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct LeaveQuery {
    /// `approvals` for what waits for the viewer's decision; otherwise one person's history.
    pub view: Option<String>,
    pub employee_id: Option<Uuid>,
    pub cursor: Option<String>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CalendarQuery {
    pub from: String,
    pub to: String,
}

/// Someone away. Colleagues get no type.
#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Away {
    pub employee_id: Uuid,
    pub employee: String,
    pub start_date: String,
    pub end_date: String,
    pub starts_midday: bool,
    pub ends_midday: bool,
    pub status: String,
    pub leave_type_id: Option<Uuid>,
    pub leave_type: Option<String>,
    pub leave_type_ar: Option<String>,
}
