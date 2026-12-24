//! Dates are YYYY-MM-DD strings; money is an integer in minor units.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::auth::AccountStatus;

/// What everyone may know about a colleague.
#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct DirectoryEntry {
    pub id: Uuid,
    pub number: i32,
    pub full_name: String,
    pub work_email: Option<String>,
    pub department_id: Option<Uuid>,
    pub department: Option<String>,
    pub department_ar: Option<String>,
    pub position_id: Option<Uuid>,
    pub position: Option<String>,
    pub position_ar: Option<String>,
    pub manager_id: Option<Uuid>,
    /// The manager's name.
    pub manager: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct Employee {
    #[serde(flatten)]
    pub entry: DirectoryEntry,
    /// For HR and the person themselves.
    pub hire_date: Option<String>,
    /// The same; set once a leaving is recorded.
    pub last_day: Option<String>,
    pub erased: bool,
    /// For HR and admins.
    pub account: Option<AccountStatus>,
    pub can: Can,
}

/// What the viewer may do with this record.
#[derive(Serialize, ToSchema)]
pub struct Can {
    pub edit: bool,
    pub view_private: bool,
    pub edit_private: bool,
    pub edit_contact: bool,
    pub view_contracts: bool,
    pub edit_contracts: bool,
    pub view_jobs: bool,
    pub edit_jobs: bool,
    pub invite: bool,
    /// Record a leaving, undo it, erase.
    pub offboard: bool,
}

#[derive(Deserialize, ToSchema)]
pub struct EmployeeInput {
    pub full_name: String,
    pub work_email: String,
    pub hire_date: String,
}

#[derive(Deserialize, ToSchema)]
pub struct NewEmployee {
    #[serde(flatten)]
    pub record: EmployeeInput,
    /// An open-ended contract from the hire date.
    pub contract: Option<FirstContract>,
    /// These three change later only through job changes.
    pub department_id: Option<Uuid>,
    pub position_id: Option<Uuid>,
    pub manager_id: Option<Uuid>,
}

#[derive(Deserialize, ToSchema)]
pub struct FirstContract {
    pub kind: ContractKind,
    pub salary_minor: i64,
}

#[derive(Default, Serialize, Deserialize, ToSchema)]
pub struct Private {
    pub birth_date: Option<String>,
    pub personal_email: Option<String>,
    pub phone: Option<String>,
    pub address: Option<String>,
    pub emergency_contact: Option<String>,
    pub national_id: Option<String>,
    pub bank_account: Option<String>,
    /// Send back what was read; a save made from an older record is refused.
    #[serde(default)]
    pub version: String,
}

#[derive(Clone, Copy, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum ContractKind {
    Permanent,
    FixedTerm,
    Intern,
    Contractor,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Contract {
    pub id: Uuid,
    pub kind: ContractKind,
    pub start: String,
    /// The last day; none for an open-ended contract.
    pub end: Option<String>,
    pub salary_minor: i64,
}

#[derive(Deserialize, ToSchema)]
pub struct ContractInput {
    pub kind: ContractKind,
    pub start: String,
    pub end: Option<String>,
    pub salary_minor: i64,
}

#[derive(Serialize, ToSchema)]
pub struct Invitation {
    /// Shown once, when the server cannot send it by email.
    pub link: Option<String>,
    /// The email already had an account, which now belongs to this record.
    pub linked: bool,
}

#[derive(Deserialize, ToSchema)]
pub struct LeavingInput {
    pub last_day: String,
    /// Who takes over the reports; needed when there are any.
    pub manager_id: Option<Uuid>,
    /// Disable the account now, not only after the last day.
    pub end_access: bool,
}

#[derive(Deserialize, ToSchema)]
pub struct EraseInput {
    /// The person's full name, typed.
    pub confirm: String,
}
