//! Employee records, private data, contracts and invitations.

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::payroll;

use super::{
    Error, Problems, Result,
    access::{Action, Grant, Viewer, grant, require},
    auth::{self, INVITE_HOURS},
    check, date,
    events::{audit, queue_email},
    is_email,
    jobs::{check_manager, unknown_choice},
    leave, normalize_email,
    secrets::Key,
};
use crate::{
    App,
    model::{
        PAGE, Page,
        auth::{AccountStatus, Purpose},
        employees::*,
    },
    repository::{auth as accounts, employees as repo, jobs, leave as leave_repo},
};

/// A generous bound that keeps sums of salaries far from overflowing.
const MAX_SALARY: i64 = 1_000_000_000_000;

pub async fn directory(
    db: &PgPool,
    search: Option<&str>,
    cursor: Option<&str>,
) -> Result<Page<DirectoryEntry>> {
    let search = search.map(str::trim).filter(|s| !s.is_empty());
    let after = cursor.and_then(|c| c.parse().ok());
    let rows = repo::directory(&mut *db.acquire().await?, search, after, PAGE as i64 + 1).await?;
    Ok(Page::of(rows, |row| row.id.to_string()))
}

/// Without email the invitation link is shown to whoever invites, who could then sign in as
/// that person. So it is shown to HR only, who may see everything about them anyway.
fn may_invite(app: &App, viewer: &Viewer) -> bool {
    app.config.mail || viewer.is_hr
}

pub async fn detail(app: &App, viewer: &Viewer, id: Uuid) -> Result<Employee> {
    let db = &mut *app.db.acquire().await?;
    let grant = grant(db, viewer, Action::ViewRecord, id).await?;
    read(app, db, viewer, &grant).await
}

async fn read(
    app: &App,
    db: &mut PgConnection,
    viewer: &Viewer,
    grant: &Grant,
) -> Result<Employee> {
    let row = repo::record(db, grant).await?;
    let may = |action| grant.also(viewer, action);
    Ok(Employee {
        entry: row.entry,
        hire_date: (viewer.is_hr || grant.own()).then_some(row.hire_date),
        last_day: row.last_day.filter(|_| viewer.is_hr || grant.own()),
        erased: row.erased,
        account: (viewer.is_hr || viewer.is_admin).then_some(row.account),
        can: Can {
            edit: may(Action::EditRecord),
            view_private: may(Action::ViewPrivate),
            edit_private: may(Action::EditPrivate),
            edit_contact: may(Action::EditContact),
            view_contracts: may(Action::ViewContracts),
            edit_contracts: may(Action::EditContracts),
            view_jobs: may(Action::ViewJobs),
            edit_jobs: may(Action::EditJobs),
            invite: may(Action::Invite) && may_invite(app, viewer),
            offboard: may(Action::Offboard),
        },
    })
}

fn record_problems(problems: &mut Problems, input: &mut EmployeeInput) -> Option<time::Date> {
    input.full_name = input.full_name.trim().to_owned();
    input.work_email = normalize_email(&input.work_email);
    if !(1..=200).contains(&input.full_name.chars().count()) {
        problems.insert("full_name", "name_length");
    }
    if !is_email(&input.work_email) {
        problems.insert("work_email", "email_invalid");
    }
    date(problems, "hire_date", &input.hire_date)
}

pub async fn create(app: &App, viewer: &Viewer, mut input: NewEmployee) -> Result<Employee> {
    require(viewer, Action::CreateEmployee)?;
    let mut problems = Problems::new();
    let hired = record_problems(&mut problems, &mut input.record);
    if let Some(contract) = &input.contract
        && !(0..=MAX_SALARY).contains(&contract.salary_minor)
    {
        problems.insert("salary_minor", "salary_invalid");
    }
    check(problems)?;
    let hired = hired.ok_or(Error::BadRequest)?;

    let mut tx = app.db.begin().await?;
    payroll::hold(&mut tx).await?;
    check_manager(&mut tx, input.manager_id).await?;
    let id = repo::insert(&mut tx, &input, hired)
        .await
        .map_err(unknown_choice)?;
    audit(&mut tx, viewer.user_id, "employee.created", Some(id), &[]).await?;
    let joined = grant(&mut tx, viewer, Action::EditJobs, id).await?;
    jobs::insert_first(&mut tx, &joined, viewer.user_id).await?;
    if let Some(first) = input.contract {
        let grant = grant(&mut tx, viewer, Action::EditContracts, id).await?;
        repo::insert_contract(&mut tx, &grant, first.kind, hired, None, first.salary_minor).await?;
        audit(&mut tx, viewer.user_id, "contract.created", Some(id), &[]).await?;
    }
    let grant = grant(&mut tx, viewer, Action::ViewRecord, id).await?;
    let employee = read(app, &mut tx, viewer, &grant).await?;
    tx.commit().await?;
    Ok(employee)
}

pub async fn update(
    app: &App,
    viewer: &Viewer,
    id: Uuid,
    mut input: EmployeeInput,
) -> Result<Employee> {
    let mut tx = app.db.begin().await?;
    // Alone: a new hire date changes how days are counted.
    leave_repo::lock_company(&mut tx, true).await?;
    let grant = grant(&mut tx, viewer, Action::EditRecord, id).await?;
    let mut problems = Problems::new();
    let hired = record_problems(&mut problems, &mut input);
    check(problems)?;
    let hired = hired.ok_or(Error::BadRequest)?;

    let old = repo::record(&mut tx, &grant).await?;
    let fields = changed([
        ("full_name", old.entry.full_name != input.full_name),
        (
            "work_email",
            old.entry.work_email.as_ref() != Some(&input.work_email),
        ),
        ("hire_date", old.hire_date != input.hire_date),
    ]);
    repo::update(&mut tx, &grant, &input, hired).await?;
    if old.hire_date != input.hire_date {
        leave::rehire(&mut tx, &grant).await?;
    }
    payroll::correct(&mut tx, viewer.user_id, id).await?;
    if !fields.is_empty() {
        audit(
            &mut tx,
            viewer.user_id,
            "employee.updated",
            Some(id),
            &fields,
        )
        .await?;
    }
    let employee = read(app, &mut tx, viewer, &grant).await?;
    tx.commit().await?;
    Ok(employee)
}

pub(super) fn changed<const N: usize>(fields: [(&'static str, bool); N]) -> Vec<&'static str> {
    fields
        .into_iter()
        .filter_map(|(name, differs)| differs.then_some(name))
        .collect()
}

async fn load_private(db: &mut PgConnection, key: &Key, grant: &Grant) -> Result<Private> {
    let Some(row) = repo::private(db, grant).await? else {
        return Ok(Private::default());
    };
    let open = |sealed: Option<Vec<u8>>, column: &str| {
        sealed
            .map(|sealed| key.open(&sealed, &place(grant, column)))
            .transpose()
    };
    Ok(Private {
        birth_date: row.birth_date,
        personal_email: row.personal_email,
        phone: row.phone,
        address: row.address,
        emergency_contact: row.emergency_contact,
        national_id: open(row.national_id_sealed, "national_id")?,
        bank_account: open(row.bank_account_sealed, "bank_account")?,
        version: row.version,
    })
}

fn place(grant: &Grant, column: &str) -> String {
    format!("{}/{column}", grant.employee())
}

pub async fn private(app: &App, viewer: &Viewer, id: Uuid) -> Result<Private> {
    let db = &mut *app.db.acquire().await?;
    let grant = grant(db, viewer, Action::ViewPrivate, id).await?;
    load_private(db, &app.config.key, &grant).await
}

/// HR saves everything; a person saves their own phone, address and emergency contact.
pub async fn save_private(
    app: &App,
    viewer: &Viewer,
    id: Uuid,
    mut input: Private,
) -> Result<Private> {
    let mut tx = app.db.begin().await?;
    // Not beside an erasure.
    payroll::hold(&mut tx).await?;
    let grant = grant(&mut tx, viewer, Action::EditContact, id).await?;
    repo::lock(&mut tx, &grant).await?;
    let old = load_private(&mut tx, &app.config.key, &grant).await?;
    // Every column is written, so what was filled in from an older record would undo a change.
    if input.version != old.version {
        return Err(Error::Conflict("changed_meanwhile"));
    }

    for value in [
        &mut input.birth_date,
        &mut input.personal_email,
        &mut input.phone,
        &mut input.address,
        &mut input.emergency_contact,
        &mut input.national_id,
        &mut input.bank_account,
    ] {
        *value = value
            .take()
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty());
    }
    let contact = [
        ("phone", old.phone != input.phone),
        ("address", old.address != input.address),
        (
            "emergency_contact",
            old.emergency_contact != input.emergency_contact,
        ),
    ];
    let restricted = [
        ("birth_date", old.birth_date != input.birth_date),
        ("personal_email", old.personal_email != input.personal_email),
        ("national_id", old.national_id != input.national_id),
        ("bank_account", old.bank_account != input.bank_account),
    ];
    if restricted.iter().any(|(_, differs)| *differs) && !grant.also(viewer, Action::EditPrivate) {
        return Err(Error::Forbidden);
    }

    let mut problems = Problems::new();
    let birth = input
        .birth_date
        .as_deref()
        .and_then(|text| date(&mut problems, "birth_date", text));
    for (field, value) in [
        ("personal_email", &input.personal_email),
        ("phone", &input.phone),
        ("address", &input.address),
        ("emergency_contact", &input.emergency_contact),
        ("national_id", &input.national_id),
        ("bank_account", &input.bank_account),
    ] {
        if value
            .as_ref()
            .is_some_and(|text| text.chars().count() > 500)
        {
            problems.insert(field, "too_long");
        }
    }
    check(problems)?;

    let fields: Vec<_> = changed(contact)
        .into_iter()
        .chain(changed(restricted))
        .collect();
    if fields.is_empty() {
        return Ok(old);
    }

    let key = &app.config.key;
    let seal = |value: &Option<String>, column: &str| {
        value
            .as_deref()
            .map(|text| key.seal(text, &place(&grant, column)))
            .transpose()
    };
    let national_id = seal(&input.national_id, "national_id")?;
    let bank_account = seal(&input.bank_account, "bank_account")?;
    repo::save_private(&mut tx, &grant, &input, birth, national_id, bank_account).await?;
    audit(
        &mut tx,
        viewer.user_id,
        "private.updated",
        Some(id),
        &fields,
    )
    .await?;
    let saved = load_private(&mut tx, key, &grant).await?;
    tx.commit().await?;
    Ok(saved)
}

pub async fn contracts(db: &PgPool, viewer: &Viewer, id: Uuid) -> Result<Vec<Contract>> {
    let db = &mut *db.acquire().await?;
    let grant = grant(db, viewer, Action::ViewContracts, id).await?;
    Ok(repo::contracts(db, &grant).await?)
}

fn contract_dates(input: &ContractInput) -> Result<(time::Date, Option<time::Date>)> {
    let mut problems = Problems::new();
    let start = date(&mut problems, "start", &input.start);
    let end = input.end.as_deref().filter(|end| !end.is_empty());
    let end = end.and_then(|end| date(&mut problems, "end", end));
    if start.zip(end).is_some_and(|(start, end)| end < start) {
        problems.insert("end", "end_before_start");
    }
    if !(0..=MAX_SALARY).contains(&input.salary_minor) {
        problems.insert("salary_minor", "salary_invalid");
    }
    check(problems)?;
    Ok((start.ok_or(Error::BadRequest)?, end))
}

/// Adds a contract, or changes the one named.
async fn write_contract(
    db: &mut PgConnection,
    viewer: &Viewer,
    employee: Uuid,
    existing: Option<Uuid>,
    input: ContractInput,
) -> Result<()> {
    let grant = grant(db, viewer, Action::EditContracts, employee).await?;
    let (start, end) = contract_dates(&input)?;
    let (kind, salary) = (input.kind, input.salary_minor);
    let action = match existing {
        Some(contract) => {
            repo::update_contract(db, &grant, contract, kind, start, end, salary).await?;
            "contract.updated"
        }
        None => {
            repo::insert_contract(db, &grant, kind, start, end, salary).await?;
            "contract.created"
        }
    };
    payroll::correct(db, viewer.user_id, employee).await?;
    // Setting one's own salary stands out in the log.
    let fields: &[&str] = if grant.own() { &["self"] } else { &[] };
    audit(db, viewer.user_id, action, Some(employee), fields).await
}

pub async fn add_contract(
    db: &PgPool,
    viewer: &Viewer,
    employee: Uuid,
    input: ContractInput,
) -> Result<()> {
    let mut tx = db.begin().await?;
    payroll::hold(&mut tx).await?;
    write_contract(&mut tx, viewer, employee, None, input).await?;
    Ok(tx.commit().await?)
}

pub async fn update_contract(
    db: &PgPool,
    viewer: &Viewer,
    contract: Uuid,
    input: ContractInput,
) -> Result<()> {
    let mut tx = db.begin().await?;
    payroll::hold(&mut tx).await?;
    let employee = repo::contract_owner(&mut tx, contract)
        .await?
        .ok_or(Error::NotFound)?;
    write_contract(&mut tx, viewer, employee, Some(contract), input).await?;
    Ok(tx.commit().await?)
}

/// Gives the employee an account and a link to choose a password, valid for seven days.
pub async fn invite(app: &App, viewer: &Viewer, id: Uuid) -> Result<Invitation> {
    let mut tx = app.db.begin().await?;
    let grant = grant(&mut tx, viewer, Action::Invite, id).await?;
    if !may_invite(app, viewer) {
        return Err(Error::Forbidden);
    }
    let person = repo::lock(&mut tx, &grant).await?;
    let Some(email) = person.work_email else {
        return Err(Error::Invalid([("work_email", "email_invalid")].into()));
    };
    // Whoever has left could not use the link.
    if person.left {
        return Err(Error::Conflict("has_left"));
    }
    let company = accounts::company_brief(&mut tx).await?;

    let existing = match person.user_id {
        Some(user) => Some(accounts::account(&mut tx, user).await?),
        None => accounts::account_by_email(&mut tx, &email).await?,
    };
    let user = match existing {
        Some(account) => match account.status {
            // Redirecting a pending admin account would hand over its rights.
            AccountStatus::Invited if account.is_admin && !viewer.is_admin => {
                return Err(Error::Forbidden);
            }
            AccountStatus::Invited => {
                accounts::set_email(&mut tx, account.id, &email).await?;
                account.id
            }
            // An account that is not yet anyone's, such as the first admin's.
            AccountStatus::Active if person.user_id.is_none() => {
                repo::link(&mut tx, &grant, account.id).await?;
                audit(&mut tx, viewer.user_id, "user.linked", Some(id), &[]).await?;
                tx.commit().await?;
                return Ok(Invitation {
                    link: None,
                    linked: true,
                });
            }
            _ => return Err(Error::Conflict("already_active")),
        },
        None => accounts::insert_invited(&mut tx, &email, company.default_locale).await?,
    };
    repo::link(&mut tx, &grant, user).await?;
    let link = auth::new_link(&mut tx, app, user, Purpose::Invite, INVITE_HOURS).await?;
    audit(&mut tx, viewer.user_id, "user.invited", Some(id), &[]).await?;
    if app.config.mail {
        let values = [
            ("link", link.as_str()),
            ("company", &company.name),
            ("name", &person.full_name),
        ];
        queue_email(&mut tx, company.default_locale, &email, "invite", &values).await?;
    }
    tx.commit().await?;
    Ok(Invitation {
        link: (!app.config.mail).then_some(link),
        linked: false,
    })
}
