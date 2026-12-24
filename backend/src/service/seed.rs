//! `crewvana seed`: an invented company, made through the services so that every rule holds
//! All dates are counted from today in the company's time zone.

use sqlx::{Connection, PgPool, postgres::PgPoolOptions};
use time::{Date, Duration};
use uuid::Uuid;

use super::{
    Error, Result, access::Viewer, auth, date, employees, leave, leave_requests,
    leave_rules::is_work_day, leaving, org, payroll,
};
use crate::{
    App, Config,
    model::{
        Locale,
        auth::{NewPassword, Setup},
        employees::*,
        leave::*,
        leave_requests::LeaveInput,
        org::OrgUnitInput,
        payroll::*,
    },
};

/// Sunday to Thursday.
const WEEK: [i16; 5] = [1, 2, 3, 4, 7];

const DEPARTMENTS: [(&str, &str); 4] = [
    ("People", "الموارد البشرية"),
    ("Engineering", "الهندسة"),
    ("Design", "التصميم"),
    ("Operations", "العمليات"),
];

/// (title, Arabic, monthly salary in whole pounds). Two per department, the lead first.
const POSITIONS: [(&str, &str, i64); 8] = [
    ("HR manager", "مدير الموارد البشرية", 42_000),
    ("HR specialist", "أخصائي موارد بشرية", 21_000),
    ("Engineering manager", "مدير الهندسة", 60_000),
    ("Software engineer", "مهندس برمجيات", 34_000),
    ("Design lead", "قائد فريق التصميم", 45_000),
    ("Product designer", "مصمم منتجات", 27_000),
    ("Operations manager", "مدير العمليات", 38_000),
    ("Coordinator", "منسق", 17_000),
];

/// Invented people: (name, email name, position). The first of a position that leads a
/// department manages it, and answers to the first person of all.
const PEOPLE: [(&str, &str, usize); 18] = [
    ("Mariam Adel", "hr", 0),
    ("Omar Haddad", "manager", 2),
    ("Salma Nabil", "employee", 3),
    ("ليلى منصور", "laila.mansour", 4),
    ("Karim Fouad", "karim.fouad", 6),
    ("يوسف الشريف", "youssef.elsherif", 1),
    ("Nour Samir", "nour.samir", 3),
    ("أحمد عبد الله", "ahmed.abdallah", 3),
    ("Daniel Rivera", "daniel.rivera", 3),
    ("هدى سليمان", "hoda.soliman", 3),
    ("Tarek Mostafa", "tarek.mostafa", 3),
    ("Farah Ezz", "farah.ezz", 5),
    ("مريم حسن", "mariam.hassan", 5),
    ("Lina Kamal", "lina.kamal", 5),
    ("خالد إبراهيم", "khaled.ibrahim", 7),
    ("Priya Nair", "priya.nair", 7),
    ("Hany Lotfy", "hany.lotfy", 7),
    ("دينا رضا", "dina.reda", 7),
];
/// Joined in the middle of last month, so one payslip is for part of it.
const JOINER: usize = 16;

fn email(name: &str) -> String {
    format!("{name}@example.com")
}

/// The `n`th work day from `today` on (0 is today or the next), or before it when negative.
fn work_day(today: Date, n: i32, holiday: Option<Date>) -> Date {
    let step = |day: Date| match n < 0 {
        true => day.previous_day(),
        false => day.next_day(),
    };
    let first = if n < 0 { step(today) } else { Some(today) };
    std::iter::successors(first, |day| step(*day))
        .filter(|day| is_work_day(*day, &WEEK) && Some(*day) != holiday)
        .nth(if n < 0 { -n - 1 } else { n } as usize)
        .unwrap_or(today)
}

fn month_before(first: Date) -> Date {
    let last = first.previous_day().unwrap_or(first);
    last.replace_day(1).unwrap_or(last)
}

/// Fills an empty database, all or nothing. A company that exists is refused by `setup`.
pub async fn run(db: &PgPool, config: Config, password: &str) -> Result<()> {
    // The one connection is in a transaction from the start, so the transactions of the
    // services are savepoints inside it. A lost connection is not replaced quietly.
    let one = PgPoolOptions::new()
        .max_connections(1)
        .max_lifetime(None)
        .idle_timeout(None)
        .test_before_acquire(false)
        .connect_with((*db.connect_options()).clone())
        .await?;
    // Forgetting it leaves sqlx counting an open transaction on the connection.
    std::mem::forget(one.acquire().await?.begin().await?);
    // Without mail: invitations come back as links and nothing is queued to these addresses.
    let config = Config {
        mail: false,
        ..config
    };
    let filled = fill(&App::new(one.clone(), config), password).await;
    if filled.is_ok() {
        sqlx::raw_sql("COMMIT").execute(&one).await?;
    }
    // Closing the connection undoes whatever was not committed.
    one.close().await;
    filled
}

/// Signs in the person whose employee record this is, through an invitation.
async fn account(app: &App, hr: &Viewer, employee: Uuid, password: &str) -> Result<Viewer> {
    let invitation = employees::invite(app, hr, employee).await?;
    let link = invitation.link.ok_or(Error::LinkInvalid)?;
    let token = link.rsplit('/').next().unwrap_or_default();
    let password = NewPassword {
        password: password.to_owned(),
    };
    let (_, session) = auth::use_link(&app.db, token, password).await?;
    let viewer = auth::viewer(&app.db, &session).await?;
    auth::logout(&app.db, &session).await?;
    Ok(viewer)
}

async fn fill(app: &App, password: &str) -> Result<()> {
    let db = &app.db;
    let setup = Setup {
        company_name: "Sample Harbor Studio".into(),
        time_zone: "Africa/Cairo".into(),
        currency: "EGP".into(),
        currency_decimals: 2,
        work_days: WEEK.to_vec(),
        email: email(PEOPLE[0].1),
        password: password.to_owned(),
    };
    let (me, session) = auth::setup(db, setup, Locale::En).await?;
    let owner = auth::viewer(db, &session).await?;
    let today =
        date(&mut Default::default(), "today", &me.company.today).ok_or(Error::BadRequest)?;
    let this_month = today.replace_day(1).map_err(anyhow::Error::from)?;
    let last_month = month_before(this_month);
    let month_earlier = month_before(last_month);

    let mut departments = Vec::new();
    for (name, name_ar) in DEPARTMENTS {
        let input = OrgUnitInput {
            name: name.into(),
            name_ar: Some(name_ar.into()),
        };
        departments.push(
            org::create(db, &owner, org::Kind::Department, input)
                .await?
                .id,
        );
    }
    let mut positions = Vec::new();
    for (name, name_ar, _) in POSITIONS {
        let input = OrgUnitInput {
            name: name.into(),
            name_ar: Some(name_ar.into()),
        };
        positions.push(
            org::create(db, &owner, org::Kind::Position, input)
                .await?
                .id,
        );
    }

    let mut people: Vec<Uuid> = Vec::new();
    let mut leads = [None; 4];
    for (i, (name, address, position)) in PEOPLE.into_iter().enumerate() {
        let department = position / 2;
        let hired = match i {
            JOINER => last_month.replace_day(9).map_err(anyhow::Error::from)?,
            // Long enough ago for a full year's leave.
            _ => month_earlier - Duration::days(800 - 37 * i as i64),
        };
        let salary = (POSITIONS[position].2 - 250 * (i as i64 % 5)) * 100;
        let new = NewEmployee {
            record: EmployeeInput {
                full_name: name.into(),
                work_email: email(address),
                hire_date: hired.to_string(),
            },
            contract: Some(FirstContract {
                kind: ContractKind::Permanent,
                salary_minor: salary,
            }),
            department_id: Some(departments[department]),
            position_id: Some(positions[position]),
            manager_id: match i {
                0 => None,
                _ => leads[department].or(people.first().copied()),
            },
        };
        let id = employees::create(app, &owner, new).await?.entry.id;
        if position % 2 == 0 {
            leads[department] = Some(id);
        }
        people.push(id);
        let private = Private {
            national_id: Some(format!("DEMO-{:04}", i + 1)),
            ..Private::default()
        };
        employees::save_private(app, &owner, id, private).await?;
    }

    // The first account exists already, so this only links it to its record.
    employees::invite(app, &owner, people[0]).await?;
    let hr = auth::viewer(db, &session).await?;
    auth::logout(db, &session).await?;
    account(app, &hr, people[1], password).await?;
    let staff = account(app, &hr, people[2], password).await?;

    // An upcoming day off, which the leave below steps over.
    let holiday = work_day(today, 12, None);
    let input = Holiday {
        day: holiday.to_string(),
        name: "Studio day (example)".into(),
        name_ar: Some("يوم الاستوديو (مثال)".into()),
    };
    leave::add_holiday(app, &hr, input).await?;

    let mut kinds = Vec::new();
    for (name, name_ar, paid, tracks_balance, confidential, annual) in [
        ("Annual leave", "إجازة سنوية", true, true, false, 42),
        ("Sick leave", "إجازة مرضية", true, false, true, 0),
        ("Unpaid leave", "إجازة بدون أجر", false, false, false, 0),
    ] {
        let input = LeaveTypeInput {
            name: name.into(),
            name_ar: Some(name_ar.into()),
            paid,
            tracks_balance,
            confidential,
            annual_half_days: annual,
            accrual: Accrual::Upfront,
            carry_cap_half_days: if tracks_balance { 10 } else { 0 },
            archived: false,
        };
        kinds.push(leave::save_type(db, &hr, None, input).await?.id);
    }
    let [annual, sick, unpaid] = kinds[..] else {
        return Err(Error::BadRequest);
    };

    // (person, type, first day, work days, approved, note of one's own request)
    let coming = |n| work_day(today, n, Some(holiday));
    let mid_last_month = last_month.replace_day(10).map_err(anyhow::Error::from)?;
    let flu = "Flu. The doctor advised two days of rest.";
    for (person, kind, first, length, approved, note) in [
        (2, sick, coming(-3), 2, true, Some(flu)),
        (2, annual, coming(15), 3, false, Some("Family visit")),
        (11, annual, coming(0), 3, true, None),
        (14, annual, coming(6), 2, true, None),
        (7, annual, coming(9), 3, false, None),
        (6, unpaid, work_day(mid_last_month, 0, None), 1, true, None),
    ] {
        // The person files their own with a note; HR files the others for them.
        let viewer = if note.is_some() { &staff } else { &hr };
        let mut last = first;
        for _ in 1..length {
            last = work_day(last + Duration::DAY, 0, Some(holiday));
        }
        // A request stays within one year.
        if last.year() != first.year() {
            last = first;
        }
        let input = LeaveInput {
            employee_id: Some(people[person]),
            leave_type_id: kind,
            start_date: first.to_string(),
            end_date: last.to_string(),
            starts_midday: false,
            ends_midday: false,
            private_note: note.map(str::to_owned),
        };
        let request = leave_requests::create(app, viewer, input).await?;
        if approved {
            leave_requests::change(app, &hr, request.id, "approved", None).await?;
        }
    }

    // Someone who has left.
    let left = LeavingInput {
        last_day: work_day(mid_last_month, 0, None).to_string(),
        manager_id: None,
        end_access: false,
    };
    leaving::record(app, &hr, people[17], left).await?;

    let mut components = Vec::new();
    for (name, name_ar, kind, amount_minor, percent_bp) in [
        (
            "Transport allowance",
            "بدل انتقال",
            PayKind::Earning,
            Some(120_000),
            None,
        ),
        (
            "Health plan",
            "التأمين الصحي",
            PayKind::Deduction,
            None,
            Some(150),
        ),
    ] {
        let input = PayComponentInput {
            name: name.into(),
            name_ar: Some(name_ar.into()),
            kind,
            amount_minor,
            percent_bp,
        };
        components.push(payroll::save_component(db, &hr, None, input).await?.id);
    }
    for (i, person) in people.iter().enumerate() {
        let component_ids = components[..1 + i % 2].to_vec();
        payroll::assign(db, &hr, *person, AssignedComponents { component_ids }).await?;
    }
    let bracket = |over_minor, rate_bp| Bracket {
        over_minor,
        rate_bp,
    };
    for (position, (name, name_ar, cap_minor, brackets)) in [
        (
            "Social insurance (example, not real law)",
            "التأمين الاجتماعي (مثال وليس قانونًا حقيقيًا)",
            Some(1_500_000),
            vec![bracket(0, 1000)],
        ),
        (
            "Income tax (example, not real law)",
            "ضريبة الدخل (مثال وليس قانونًا حقيقيًا)",
            None,
            vec![
                bracket(0, 0),
                bracket(800_000, 1000),
                bracket(3_000_000, 2000),
            ],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let input = PayRuleInput {
            name: name.into(),
            name_ar: Some(name_ar.into()),
            cap_minor,
            brackets,
            position: position as i32 + 1,
            enabled: true,
        };
        payroll::save_rule(db, &hr, None, input).await?;
    }

    // Two months that are done, and this one as a draft.
    for month in [month_earlier, last_month] {
        let period = month.to_string()[..7].to_owned();
        let run = payroll::create_run(db, &hr, NewPayrollRun { period }).await?;
        payroll::finalize(app, &hr, run.run.id).await?;
    }
    let bonus = PayAdjustmentInput {
        employee_id: people[6],
        amount_minor: 250_000,
        reason: "Project bonus".into(),
    };
    payroll::add_adjustment(db, &hr, bonus).await?;
    let period = this_month.to_string()[..7].to_owned();
    payroll::create_run(db, &hr, NewPayrollRun { period }).await?;
    Ok(())
}
