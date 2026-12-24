//! Who may do what. Private data is reached only through a `Grant`,
//! and only this file can make one.

use sqlx::PgConnection;
use uuid::Uuid;

use super::{Error, Result, events::audit};
use crate::repository::employees as repo;

pub mod approvers;

/// The signed-in account.
#[derive(Debug, Default, sqlx::FromRow)]
pub struct Viewer {
    pub user_id: Uuid,
    pub is_admin: bool,
    pub is_hr: bool,
    pub employee_id: Option<Uuid>,
    /// No other active account is HR.
    pub sole_hr: bool,
}

/// What the viewer is to the employee in question.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Relation {
    Own,
    Report,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    ViewRecord,
    EditRecord,
    ViewPrivate,
    EditPrivate,
    EditContact,
    ViewContracts,
    EditContracts,
    ViewJobs,
    EditJobs,
    ViewDocuments,
    UploadDocument,
    /// Also sees what is not shared with the person.
    EditDocuments,
    ViewBalances,
    AdjustBalance,
    /// Components, pay rules and runs.
    ManagePay,
    /// One person's components and adjustments.
    EditPay,
    ViewPayslips,
    /// File leave: the person, or HR for them.
    RequestLeave,
    /// Leave types, holidays and the work week; everyone reads them.
    EditLeave,
    /// The company's name and time zone.
    EditCompany,
    Invite,
    CreateEmployee,
    /// Departments and positions; everyone reads them.
    EditOrg,
    ManageAccounts,
    ViewAudit,
    /// Record a leaving, undo it, erase: never one's own.
    Offboard,
}

pub fn allowed(viewer: &Viewer, relation: Relation, action: Action) -> bool {
    use Action::*;
    let own = relation == Relation::Own;
    match action {
        ViewRecord => true,
        EditRecord | EditPrivate | CreateEmployee | EditOrg | EditJobs | EditDocuments
        | EditLeave => viewer.is_hr,
        ViewPrivate | EditContact | ViewContracts | ViewDocuments | UploadDocument
        | RequestLeave => viewer.is_hr || own,
        ViewJobs | ViewBalances => viewer.is_hr || own || relation == Relation::Report,
        // HR sets their own salary and days only when nobody else can.
        EditContracts | AdjustBalance => viewer.is_hr && (!own || viewer.sole_hr),
        ManagePay => viewer.is_hr,
        ViewPayslips => viewer.is_hr || own,
        // Like salary: HR changes their own pay only when nobody else can.
        EditPay => viewer.is_hr && (!own || viewer.sole_hr),
        Invite => viewer.is_hr || viewer.is_admin,
        ManageAccounts | EditCompany => viewer.is_admin,
        ViewAudit => viewer.is_hr || viewer.is_admin,
        Offboard => viewer.is_hr && !own,
    }
}

/// For actions that are about no particular person.
pub fn require(viewer: &Viewer, action: Action) -> Result<()> {
    match allowed(viewer, Relation::Other, action) {
        true => Ok(()),
        false => Err(Error::Forbidden),
    }
}

/// Permission to act on one employee.
pub struct Grant {
    employee: Uuid,
    relation: Relation,
    erased: bool,
}

/// What an erased record no longer takes.
fn frozen(action: Action) -> bool {
    use Action::*;
    matches!(
        action,
        EditRecord
            | EditPrivate
            | EditContact
            | EditJobs
            | EditDocuments
            | UploadDocument
            | RequestLeave
            | Invite
            | Offboard
    )
}

impl Grant {
    pub fn employee(&self) -> Uuid {
        self.employee
    }

    pub fn own(&self) -> bool {
        self.relation == Relation::Own
    }

    /// Whether this viewer may also do something else with the same employee.
    pub fn also(&self, viewer: &Viewer, action: Action) -> bool {
        allowed(viewer, self.relation, action) && !(self.erased && frozen(action))
    }
}

/// Refuses with 404 what the viewer may not even see, and with 403 what they may see but not do.
/// Opening someone else's private data or salary is written to the audit log.
pub async fn grant(
    db: &mut PgConnection,
    viewer: &Viewer,
    action: Action,
    employee: Uuid,
) -> Result<Grant> {
    let (reports, erased) = repo::reports_to(db, employee, viewer.employee_id)
        .await?
        .ok_or(Error::NotFound)?;
    let own = viewer.employee_id == Some(employee);
    let relation = match () {
        () if own => Relation::Own,
        () if reports => Relation::Report,
        () => Relation::Other,
    };
    if !allowed(viewer, relation, action) {
        // What would have to be visible for a refusal to admit that the thing exists.
        let seen = match action {
            Action::EditPrivate | Action::EditContact | Action::ViewPrivate => Action::ViewPrivate,
            Action::EditContracts | Action::ViewContracts => Action::ViewContracts,
            Action::EditJobs | Action::ViewJobs => Action::ViewJobs,
            Action::UploadDocument | Action::EditDocuments | Action::ViewDocuments => {
                Action::ViewDocuments
            }
            Action::AdjustBalance | Action::ViewBalances | Action::RequestLeave => {
                Action::ViewBalances
            }
            Action::EditPay | Action::ManagePay => Action::ManagePay,
            Action::ViewPayslips => Action::ViewPayslips,
            _ => Action::ViewRecord,
        };
        let visible = action != seen && allowed(viewer, relation, seen);
        return Err(if visible {
            Error::Forbidden
        } else {
            Error::NotFound
        });
    }
    if erased && frozen(action) {
        return Err(Error::Conflict("erased"));
    }
    let viewed = match action {
        Action::ViewPrivate => Some("private.viewed"),
        Action::ViewContracts => Some("contracts.viewed"),
        Action::ViewPayslips => Some("payslips.viewed"),
        _ => None,
    };
    if let Some(event) = viewed.filter(|_| !own) {
        audit(db, viewer.user_id, event, Some(employee), &[]).await?;
    }
    Ok(Grant {
        employee,
        relation,
        erased,
    })
}

#[cfg(test)]
mod tests {
    use super::{Action::*, Relation::*, *};

    #[test]
    fn matrix() {
        let viewer = |is_admin, is_hr, sole_hr| Viewer {
            is_admin,
            is_hr,
            sole_hr,
            ..Viewer::default()
        };
        let admin = viewer(true, false, false);
        let hr = viewer(false, true, false);
        let only_hr = viewer(false, true, true);
        let person = viewer(false, false, false);
        // Each row: action, then admin, HR, self, manager, colleague.
        #[rustfmt::skip]
        let table = [
            (ViewRecord,     [true,  true,  true,  true,  true ]),
            (EditRecord,     [false, true,  false, false, false]),
            (ViewPrivate,    [false, true,  true,  false, false]),
            (EditPrivate,    [false, true,  false, false, false]),
            (EditContact,    [false, true,  true,  false, false]),
            (ViewContracts,  [false, true,  true,  false, false]),
            (EditContracts,  [false, true,  false, false, false]),
            (ViewJobs,       [false, true,  true,  true,  false]),
            (EditJobs,       [false, true,  false, false, false]),
            (ViewDocuments,  [false, true,  true,  false, false]),
            (UploadDocument, [false, true,  true,  false, false]),
            (EditDocuments,  [false, true,  false, false, false]),
            (ViewBalances,   [false, true,  true,  true,  false]),
            (AdjustBalance,  [false, true,  false, false, false]),
            (RequestLeave,   [false, true,  true,  false, false]),
            (EditLeave,      [false, true,  false, false, false]),
            (ManagePay,      [false, true,  false, false, false]),
            (EditPay,        [false, true,  false, false, false]),
            (ViewPayslips,   [false, true,  true,  false, false]),
            (EditCompany,    [true,  false, false, false, false]),
            (Invite,         [true,  true,  false, false, false]),
            (CreateEmployee, [false, true,  false, false, false]),
            (EditOrg,        [false, true,  false, false, false]),
            (ManageAccounts, [true,  false, false, false, false]),
            (ViewAudit,      [true,  true,  false, false, false]),
            (Offboard,       [false, true,  false, false, false]),
        ];
        for (action, expected) in table {
            let got = [
                allowed(&admin, Other, action),
                allowed(&hr, Other, action),
                allowed(&person, Own, action),
                allowed(&person, Report, action),
                allowed(&person, Other, action),
            ];
            assert_eq!(got, expected, "{action:?}");
        }
        assert!(!allowed(&only_hr, Own, Offboard));
        assert!(!allowed(&hr, Own, EditContracts));
        assert!(allowed(&only_hr, Own, EditContracts));
        assert!(!allowed(&hr, Own, EditPay));
        assert!(allowed(&only_hr, Own, EditPay));
        assert!(!allowed(&hr, Own, AdjustBalance));
        assert!(allowed(&only_hr, Own, AdjustBalance));
    }
}
