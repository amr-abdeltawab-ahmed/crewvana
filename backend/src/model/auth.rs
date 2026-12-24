use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::Locale;

#[derive(Deserialize, ToSchema)]
pub struct Setup {
    pub company_name: String,
    /// An IANA name such as Africa/Cairo.
    pub time_zone: String,
    /// ISO 4217 code.
    pub currency: String,
    pub currency_decimals: i16,
    /// 1 is Monday, 7 is Sunday.
    pub work_days: Vec<i16>,
    pub email: String,
    pub password: String,
}

#[derive(Deserialize, ToSchema)]
pub struct Credentials {
    pub email: String,
    pub password: String,
}

#[derive(Deserialize, ToSchema)]
pub struct Preferences {
    pub locale: Locale,
}

#[derive(Serialize, ToSchema)]
pub struct SetupState {
    pub needed: bool,
    /// Whether this server can send email.
    pub email: bool,
}

#[derive(Deserialize, ToSchema)]
pub struct Forgot {
    pub email: String,
}

#[derive(Deserialize, ToSchema)]
pub struct NewPassword {
    pub password: String,
}

#[derive(Deserialize, ToSchema)]
pub struct PasswordChange {
    pub current: String,
    pub password: String,
}

#[derive(Serialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub enum Purpose {
    Invite,
    Reset,
}

/// What an invitation or reset link is for.
#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Link {
    pub purpose: Purpose,
    pub email: String,
}

#[derive(Serialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub enum AccountStatus {
    None,
    Invited,
    Active,
    Disabled,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Account {
    pub id: Uuid,
    pub email: String,
    pub name: Option<String>,
    pub is_admin: bool,
    pub is_hr: bool,
    pub status: AccountStatus,
}

/// The whole state of an account's access.
#[derive(Deserialize, ToSchema)]
pub struct Access {
    pub is_admin: bool,
    pub is_hr: bool,
    pub disabled: bool,
}

/// The signed-in person and the company.
#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Me {
    pub email: String,
    pub locale: Locale,
    pub is_admin: bool,
    pub is_hr: bool,
    /// The person's own employee record, if there is one.
    pub employee_id: Option<Uuid>,
    #[sqlx(flatten)]
    pub company: Company,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Company {
    pub name: String,
    pub time_zone: String,
    pub currency: String,
    pub currency_decimals: i16,
    pub work_days: Vec<i16>,
    /// Today in the company's time zone, YYYY-MM-DD.
    pub today: String,
}
