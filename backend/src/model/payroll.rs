//! Money is an integer in minor units, percentages are basis points, months are YYYY-MM.

use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

pub use crate::service::pay_rules::Bracket;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub enum PayKind {
    Earning,
    Deduction,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct PayComponent {
    pub id: Uuid,
    pub name: String,
    pub name_ar: Option<String>,
    pub kind: PayKind,
    pub amount_minor: Option<i64>,
    pub percent_bp: Option<i32>,
}

/// Exactly one of the amount and the percentage of the base.
#[derive(Deserialize, ToSchema)]
pub struct PayComponentInput {
    pub name: String,
    pub name_ar: Option<String>,
    pub kind: PayKind,
    pub amount_minor: Option<i64>,
    pub percent_bp: Option<i32>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct PayRule {
    pub id: Uuid,
    pub name: String,
    pub name_ar: Option<String>,
    pub cap_minor: Option<i64>,
    #[sqlx(json)]
    pub brackets: Vec<Bracket>,
    pub position: i32,
    pub enabled: bool,
}

#[derive(Deserialize, ToSchema)]
pub struct PayRuleInput {
    pub name: String,
    pub name_ar: Option<String>,
    pub cap_minor: Option<i64>,
    /// In ascending `over_minor` order.
    pub brackets: Vec<Bracket>,
    pub position: i32,
    pub enabled: bool,
}

/// All the components one person has.
#[derive(Serialize, Deserialize, ToSchema)]
pub struct AssignedComponents {
    pub component_ids: Vec<Uuid>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct PayAdjustment {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub employee: String,
    pub amount_minor: i64,
    pub reason: String,
    /// manual or correction.
    pub source: String,
    /// The month a correction is for.
    pub for_period: Option<String>,
    /// The finalized run that paid it.
    pub run_id: Option<Uuid>,
}

#[derive(Deserialize, ToSchema)]
pub struct PayAdjustmentInput {
    pub employee_id: Uuid,
    /// Added to the pay; negative takes away.
    pub amount_minor: i64,
    /// Printed on the payslip.
    pub reason: String,
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PayQuery {
    pub employee_id: Option<Uuid>,
    pub cursor: Option<String>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct PayrollRun {
    pub id: Uuid,
    pub period: String,
    /// draft or finalized.
    pub status: String,
    pub payslips: i64,
    pub gross_minor: i64,
    pub net_minor: i64,
}

#[derive(Deserialize, ToSchema)]
pub struct NewPayrollRun {
    pub period: String,
}

#[derive(Serialize, ToSchema)]
pub struct PayrollRunDetail {
    #[serde(flatten)]
    pub run: PayrollRun,
    pub items: Vec<Payslip>,
}

#[derive(PartialEq, Serialize, ToSchema, sqlx::FromRow)]
pub struct PayslipLine {
    pub kind: PayKind,
    pub label: String,
    pub label_ar: Option<String>,
    pub amount_minor: i64,
    pub fixed_minor: Option<i64>,
    pub percent_bp: Option<i32>,
}

/// What is calculated, and frozen with the run. A draft is compared with a new one of these.
#[derive(PartialEq, Serialize, ToSchema, sqlx::FromRow)]
pub struct Slip {
    pub employee_id: Uuid,
    pub employee_name: String,
    pub position_title: Option<String>,
    pub position_title_ar: Option<String>,
    pub work_days: Vec<i16>,
    pub period_half_days: i32,
    pub paid_half_days: i32,
    pub unpaid_half_days: i32,
    pub base_minor: i64,
    pub gross_minor: i64,
    pub deductions_minor: i64,
    pub net_minor: i64,
    #[sqlx(skip)]
    pub lines: Vec<PayslipLine>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Payslip {
    pub id: Uuid,
    pub run_id: Uuid,
    pub period: String,
    pub status: String,
    pub currency: String,
    pub currency_decimals: i16,
    #[serde(flatten)]
    #[sqlx(flatten)]
    pub slip: Slip,
}
