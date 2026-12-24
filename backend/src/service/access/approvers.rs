//! Who may decide a person's leave: worked out when asked, never stored. A child
//! of `access`, as deciding comes with a `Grant` that the matrix cannot express.

use sqlx::PgConnection;
use uuid::Uuid;

use super::{Grant, Relation};
use crate::repository::leave_requests::{self as repo, Person};

pub struct Approvers {
    employee: Uuid,
    people: Vec<Person>,
    /// The nearest manager up the line who is not away today.
    primary: Option<Uuid>,
}

pub async fn approvers(db: &mut PgConnection, employee: Uuid) -> sqlx::Result<Approvers> {
    let people = repo::people(db, employee).await?;
    let primary = people
        .iter()
        .filter(|p| p.depth.is_some() && !p.away)
        .min_by_key(|p| p.depth)
        .map(|p| p.user_id);
    Ok(Approvers {
        employee,
        people,
        primary,
    })
}

impl Approvers {
    /// The primary approver, the direct manager and HR; if there is none of them, an admin.
    fn deciders(&self) -> Vec<&Person> {
        let usual: Vec<_> = self
            .people
            .iter()
            .filter(|p| p.is_hr || p.depth == Some(1) || Some(p.user_id) == self.primary)
            .collect();
        match usual.is_empty() {
            true => self.people.iter().filter(|p| p.is_admin).collect(),
            false => usual,
        }
    }

    pub fn may(&self, user: Uuid) -> bool {
        self.deciders().iter().any(|p| p.user_id == user)
    }

    /// Nobody else exists who could decide.
    pub fn nobody(&self) -> bool {
        self.deciders().is_empty()
    }

    /// The user's place up the reporting line.
    pub fn depth(&self, user: Uuid) -> Option<i32> {
        self.people.iter().find(|p| p.user_id == user)?.depth
    }

    /// Whom to tell: the primary approver, else all HR, else whoever can decide.
    pub fn told(&self) -> Vec<&Person> {
        let mut told = self.deciders();
        if let Some(primary) = self.primary {
            told.retain(|p| p.user_id == primary);
        } else if told.iter().any(|p| p.is_hr) {
            told.retain(|p| p.is_hr);
        }
        told
    }

    /// For moving the days of a request that this user decides.
    pub fn grant(&self, user: Uuid) -> Option<Grant> {
        self.may(user).then_some(Grant {
            employee: self.employee,
            relation: Relation::Other,
            erased: false,
        })
    }
}
