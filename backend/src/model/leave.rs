//! Amounts are half days; dates are YYYY-MM-DD strings.

use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub enum Accrual {
    Upfront,
    Monthly,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct LeaveType {
    pub id: Uuid,
    pub name: String,
    pub name_ar: Option<String>,
    pub paid: bool,
    pub tracks_balance: bool,
    pub confidential: bool,
    pub annual_half_days: i32,
    pub accrual: Accrual,
    pub carry_cap_half_days: i32,
    pub archived: bool,
}

/// The whole type. `paid` and `tracks_balance` are fixed once it exists.
#[derive(Deserialize, ToSchema)]
pub struct LeaveTypeInput {
    pub name: String,
    pub name_ar: Option<String>,
    pub paid: bool,
    pub tracks_balance: bool,
    pub confidential: bool,
    pub annual_half_days: i32,
    pub accrual: Accrual,
    pub carry_cap_half_days: i32,
    #[serde(default)]
    pub archived: bool,
}

#[derive(Serialize, Deserialize, ToSchema, sqlx::FromRow)]
pub struct Holiday {
    pub day: String,
    pub name: String,
    pub name_ar: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct CompanyInput {
    pub name: String,
    pub time_zone: String,
    /// 1 is Monday, 7 is Sunday.
    pub work_days: Vec<i16>,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct YearQuery {
    pub year: Option<i32>,
}

/// One leave type in one year.
#[derive(Serialize, ToSchema)]
pub struct Balance {
    pub leave_type_id: Uuid,
    pub name: String,
    pub name_ar: Option<String>,
    pub year: i32,
    /// For the whole year.
    pub entitled: i32,
    pub carried: i32,
    pub adjusted: i32,
    pub taken: i32,
    pub pending: i32,
    /// Of `entitled`, by today.
    pub accrued: i32,
    /// `accrued + carried + adjusted - taken - pending`.
    pub available: i32,
    /// Above the carry-over cap if nothing more is booked.
    pub lapses: i32,
    /// For HR only.
    pub adjustments: Vec<Adjustment>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Adjustment {
    #[serde(skip)]
    pub leave_type_id: Uuid,
    pub half_days: i32,
    pub reason: String,
    pub at: String,
    /// The email of who recorded it.
    pub recorded_by: Option<String>,
}

#[derive(Deserialize, ToSchema)]
pub struct AdjustmentInput {
    pub leave_type_id: Uuid,
    pub year: i32,
    /// Added to the balance; negative takes away.
    pub half_days: i32,
    pub reason: String,
}
