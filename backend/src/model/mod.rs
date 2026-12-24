pub mod auth;
pub mod documents;
pub mod employees;
pub mod events;
pub mod jobs;
pub mod leave;
pub mod leave_requests;
pub mod org;
pub mod payroll;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub enum Locale {
    #[default]
    En,
    Ar,
}

/// One page of a list; `next` is the cursor of the following one.
#[derive(Serialize, ToSchema)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next: Option<String>,
}

pub const PAGE: usize = 50;

impl<T> Page<T> {
    /// From one row more than a page holds.
    pub fn of(mut rows: Vec<T>, cursor: impl Fn(&T) -> String) -> Self {
        let more = rows.len() > PAGE;
        rows.truncate(PAGE);
        let next = rows.last().filter(|_| more).map(cursor);
        Self { items: rows, next }
    }
}
