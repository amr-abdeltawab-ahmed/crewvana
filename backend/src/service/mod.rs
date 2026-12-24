pub mod access;
pub mod auth;
pub mod documents;
pub mod employees;
pub mod events;
pub mod i18n;
pub mod jobs;
pub mod leave;
pub mod leave_requests;
pub mod leave_rules;
pub mod leaving;
pub mod org;
pub mod pay_rules;
pub mod payroll;
pub mod pdf;
pub mod secrets;
pub mod seed;

use std::collections::BTreeMap;

use time::{Date, macros::format_description};

/// Field name to message key.
pub type Problems = BTreeMap<&'static str, &'static str>;

#[derive(Debug)]
pub enum Error {
    BadRequest,
    Invalid(Problems),
    Unauthenticated,
    BadCredentials,
    CrossOrigin,
    Forbidden,
    NotFound,
    /// An invitation or reset link that is unknown, used or too old.
    LinkInvalid,
    /// The code of what is in the way.
    Conflict(&'static str),
    /// A conflict about these people, who are named in its message.
    Named(&'static str, Vec<String>),
    TooManyAttempts,
    Internal(anyhow::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Constraints that a person can run into, by name.
impl From<sqlx::Error> for Error {
    fn from(error: sqlx::Error) -> Self {
        // Text that PostgreSQL cannot hold, such as a null byte.
        if let Some("22021" | "22P05") = error.as_database_error().and_then(|e| e.code()).as_deref()
        {
            return Self::BadRequest;
        }
        match error.as_database_error().and_then(|e| e.constraint()) {
            Some("contracts_no_overlap") => Self::Conflict("contract_overlap"),
            Some("users_email_key" | "employees_user_id_key") => Self::Conflict("email_taken"),
            Some("departments_name_key" | "positions_title_key" | "leave_types_name_key") => {
                Self::Invalid([("name", "name_taken")].into())
            }
            Some("holidays_pkey") => Self::Invalid([("day", "holiday_exists")].into()),
            Some("leave_balances_not_overdrawn") => Self::Conflict("balance_too_low"),
            Some("payroll_runs_one_per_period") => Self::Conflict("run_exists"),
            Some("payroll_runs_one_draft") => Self::Conflict("draft_exists"),
            Some("employee_components_component_id_fkey") => {
                Self::Invalid([("component_ids", "choice_unknown")].into())
            }
            Some("leave_requests_no_overlap") => Self::Conflict("leave_overlap"),
            Some("documents_leave_request_fkey") => {
                Self::Invalid([("leave_request_id", "choice_unknown")].into())
            }
            // Reached by deleting; writers read these as an unknown choice.
            Some("employees_department_id_fkey" | "job_changes_department_id_fkey") => {
                Self::Conflict("department_in_use")
            }
            Some("employees_position_id_fkey" | "job_changes_position_id_fkey") => {
                Self::Conflict("position_in_use")
            }
            Some("employees_no_cycle" | "job_changes_not_own_manager") => {
                Self::Conflict("reporting_cycle")
            }
            _ => Self::Internal(error.into()),
        }
    }
}

impl From<anyhow::Error> for Error {
    fn from(error: anyhow::Error) -> Self {
        Self::Internal(error)
    }
}

pub fn check(problems: Problems) -> Result<()> {
    match problems.is_empty() {
        true => Ok(()),
        false => Err(Error::Invalid(problems)),
    }
}

fn normalize_email(email: &str) -> String {
    email.trim().to_lowercase()
}

fn is_email(email: &str) -> bool {
    email.len() <= 254
        && !email.contains(char::is_whitespace)
        && email.split_once('@').is_some_and(|(name, domain)| {
            !name.is_empty() && !domain.is_empty() && !domain.contains('@')
        })
}

/// Notes the problem and returns nothing when `text` is not a YYYY-MM-DD date.
fn date(problems: &mut Problems, field: &'static str, text: &str) -> Option<Date> {
    let format = format_description!("[year]-[month]-[day]");
    let date = Date::parse(text, &format)
        .ok()
        .filter(|date| (1900..=2200).contains(&date.year()));
    if date.is_none() {
        problems.insert(field, "date_invalid");
    }
    date
}
