//! Setup, sign-in, sessions, links, passwords and account access.

use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};

use argon2::{Argon2, PasswordHasher, PasswordVerifier, password_hash::phc::PasswordHash};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, PgPool};
use tokio::sync::Semaphore;
use uuid::Uuid;

use super::{
    Error, Problems, Result,
    access::{Action, Viewer, require},
    check,
    events::{audit, queue_email, tell},
    is_email, normalize_email as normalize,
};
use crate::{
    App,
    model::{Locale, PAGE, Page, auth::*},
    repository::{auth as repo, leaving},
};

/// Each hash takes about 19 MiB, so only a few run at once.
static ARGON: Semaphore = Semaphore::const_new(4);
const WINDOW: Duration = Duration::from_secs(5 * 60);
const TRIES: usize = 10;
pub const INVITE_HOURS: i32 = 7 * 24;
const RESET_HOURS: i32 = 1;

/// Recent sign-in tries per address and per email. In memory: there is one instance.
#[derive(Default)]
pub struct Attempts(Mutex<HashMap<String, Vec<Instant>>>);

impl Attempts {
    fn count(&self, keys: &[String; 2]) -> Result<()> {
        let mut seen = self.0.lock().expect("attempts lock");
        seen.retain(|_, at| {
            at.retain(|at| at.elapsed() < WINDOW);
            !at.is_empty()
        });
        if keys
            .iter()
            .any(|key| seen.get(key).map_or(0, Vec::len) >= TRIES)
        {
            return Err(Error::TooManyAttempts);
        }
        for key in keys {
            seen.entry(key.clone()).or_default().push(Instant::now());
        }
        Ok(())
    }

    /// A try that succeeded does not count: a whole office may share one address.
    fn forgive(&self, keys: &[String; 2]) {
        let mut seen = self.0.lock().expect("attempts lock");
        for key in keys {
            seen.get_mut(key).and_then(Vec::pop);
        }
    }
}

pub async fn setup_needed(db: &PgPool) -> Result<bool> {
    Ok(!repo::company_exists(&mut *db.acquire().await?).await?)
}

/// Creates the company and its first account, and signs that account in. Works once.
pub async fn setup(db: &PgPool, mut input: Setup, locale: Locale) -> Result<(Me, String)> {
    if !setup_needed(db).await? {
        return Err(Error::Conflict("already_set_up"));
    }
    input.company_name = input.company_name.trim().to_owned();
    input.email = normalize(&input.email);
    input.currency = input.currency.trim().to_uppercase();
    input.work_days.sort_unstable();
    input.work_days.dedup();

    let mut problems = Problems::new();
    if !(1..=200).contains(&input.company_name.chars().count()) {
        problems.insert("company_name", "name_length");
    }
    if !is_email(&input.email) {
        problems.insert("email", "email_invalid");
    }
    check_password(&mut problems, &input.password);
    if input.currency.len() != 3 || !input.currency.chars().all(|c| c.is_ascii_uppercase()) {
        problems.insert("currency", "currency_invalid");
    }
    if ![0, 2, 3].contains(&input.currency_decimals) {
        problems.insert("currency_decimals", "decimals_invalid");
    }
    if input.work_days.is_empty() || input.work_days.iter().any(|day| !(1..=7).contains(day)) {
        problems.insert("work_days", "work_days_invalid");
    }
    if !repo::time_zone_exists(&mut *db.acquire().await?, &input.time_zone).await? {
        problems.insert("time_zone", "time_zone_unknown");
    }
    check(problems)?;

    let hash = hash(input.password.clone()).await?;
    let mut tx = db.begin().await?;
    repo::lock_setup(&mut tx).await?;
    if repo::company_exists(&mut tx).await? {
        return Err(Error::Conflict("already_set_up"));
    }
    repo::insert_company(&mut tx, &input, locale).await?;
    let user = repo::insert_owner(&mut tx, &input.email, &hash, locale).await?;
    audit(&mut tx, user, "company.created", None, &[]).await?;
    let token = start_session(&mut tx, user).await?;
    let me = repo::me(&mut tx, user).await?;
    tx.commit().await?;
    Ok((me, token))
}

/// The language used to sign in becomes the account's language.
pub async fn login(
    db: &PgPool,
    attempts: &Attempts,
    address: &str,
    input: Credentials,
    locale: Locale,
) -> Result<(Me, String)> {
    let email = normalize(&input.email);
    // No account has a longer address, and it is not worth remembering.
    if email.len() > 254 {
        return Err(Error::BadCredentials);
    }
    let keys = [format!("ip:{address}"), format!("email:{email}")];
    attempts.count(&keys)?;

    let found = repo::password_hash(&mut *db.acquire().await?, &email).await?;
    let (user, hash) = found.unzip();
    if !verify(input.password, hash).await? {
        return Err(Error::BadCredentials);
    }
    let user = user.ok_or(Error::BadCredentials)?;
    attempts.forgive(&keys);

    let mut tx = db.begin().await?;
    repo::set_locale(&mut tx, user, locale).await?;
    let token = start_session(&mut tx, user).await?;
    let me = repo::me(&mut tx, user).await?;
    tx.commit().await?;
    Ok((me, token))
}

pub async fn viewer(db: &PgPool, token: &str) -> Result<Viewer> {
    repo::session_viewer(&mut *db.acquire().await?, &digest(token))
        .await?
        .ok_or(Error::Unauthenticated)
}

pub async fn logout(db: &PgPool, token: &str) -> Result<()> {
    Ok(repo::delete_session(&mut *db.acquire().await?, &digest(token)).await?)
}

pub async fn me(db: &PgPool, user: Uuid) -> Result<Me> {
    Ok(repo::me(&mut *db.acquire().await?, user).await?)
}

pub async fn set_locale(db: &PgPool, user: Uuid, locale: Locale) -> Result<Me> {
    let mut db = db.acquire().await?;
    repo::set_locale(&mut db, user, locale).await?;
    Ok(repo::me(&mut db, user).await?)
}

fn check_password(problems: &mut Problems, password: &str) {
    if !(10..=128).contains(&password.chars().count()) {
        problems.insert("password", "password_length");
    }
}

/// A new single-use link; earlier unused ones of the account stop working.
pub(super) async fn new_link(
    db: &mut PgConnection,
    app: &App,
    user: Uuid,
    purpose: Purpose,
    hours: i32,
) -> Result<String> {
    let token = random_token();
    let path = match purpose {
        Purpose::Invite => "accept",
        Purpose::Reset => "reset",
    };
    repo::delete_tokens(db, user).await?;
    repo::insert_token(db, &digest(&token), user, purpose, hours).await?;
    Ok(format!("{}/{path}/{token}", app.config.url))
}

pub async fn link(db: &PgPool, token: &str) -> Result<Link> {
    repo::link(&mut *db.acquire().await?, &digest(token))
        .await?
        .ok_or(Error::LinkInvalid)
}

/// Sets the password that an invitation or reset link allows, and signs in.
pub async fn use_link(db: &PgPool, token: &str, input: NewPassword) -> Result<(Me, String)> {
    link(db, token).await?;
    let mut problems = Problems::new();
    check_password(&mut problems, &input.password);
    check(problems)?;
    let hash = hash(input.password).await?;

    let mut tx = db.begin().await?;
    // Only one of two uses at the same moment finds the token unused.
    let user = repo::use_token(&mut tx, &digest(token))
        .await?
        .ok_or(Error::LinkInvalid)?;
    let session = replace_password(&mut tx, user, &hash).await?;
    let me = repo::me(&mut tx, user).await?;
    tx.commit().await?;
    Ok((me, session))
}

/// Ends every session and open link of the account, then starts one session.
async fn replace_password(db: &mut PgConnection, user: Uuid, hash: &str) -> Result<String> {
    repo::set_password(db, user, hash).await?;
    repo::delete_sessions(db, user).await?;
    repo::delete_tokens(db, user).await?;
    audit(db, user, "user.password_set", None, &[]).await?;
    start_session(db, user).await
}

pub async fn change_password(
    app: &App,
    viewer: &Viewer,
    input: PasswordChange,
) -> Result<(Me, String)> {
    let user = viewer.user_id;
    let keys = [format!("change:{user}"), format!("change-too:{user}")];
    app.attempts.count(&keys)?;
    let current = repo::password_of(&mut *app.db.acquire().await?, user).await?;
    let right = verify(input.current, current).await?;
    let mut problems = Problems::new();
    if !right {
        problems.insert("current", "password_wrong");
    } else {
        app.attempts.forgive(&keys);
    }
    check_password(&mut problems, &input.password);
    check(problems)?;
    let hash = hash(input.password).await?;

    let mut tx = app.db.begin().await?;
    let session = replace_password(&mut tx, user, &hash).await?;
    let me = repo::me(&mut tx, user).await?;
    tx.commit().await?;
    Ok((me, session))
}

/// Answers the same, and as fast, whether or not the address has an account: the work
/// happens after the answer.
pub fn forgot(app: &App, address: &str, email: &str) -> Result<()> {
    let email = normalize(email);
    if email.len() > 254 {
        return Ok(());
    }
    app.attempts
        .count(&[format!("forgot-ip:{address}"), format!("forgot:{email}")])?;
    if app.config.mail {
        let app = app.clone();
        tokio::spawn(async move {
            if let Err(error) = send_reset(&app, &email).await {
                tracing::error!("reset link: {error:?}");
            }
        });
    }
    Ok(())
}

async fn send_reset(app: &App, email: &str) -> Result<()> {
    let mut tx = app.db.begin().await?;
    let Some((user, locale)) = repo::resettable(&mut tx, email).await? else {
        return Ok(());
    };
    let link = new_link(&mut tx, app, user, Purpose::Reset, RESET_HOURS).await?;
    queue_email(&mut tx, locale, email, "reset", &[("link", &link)]).await?;
    Ok(tx.commit().await?)
}

/// For whoever runs a server without email: a reset link for an account that is locked out.
pub async fn reset_link(app: &App, email: &str) -> Result<String> {
    let mut tx = app.db.begin().await?;
    let (user, _) = repo::resettable(&mut tx, &normalize(email))
        .await?
        .ok_or(Error::NotFound)?;
    let link = new_link(&mut tx, app, user, Purpose::Reset, RESET_HOURS).await?;
    tx.commit().await?;
    Ok(link)
}

pub async fn accounts(db: &PgPool, viewer: &Viewer, cursor: Option<&str>) -> Result<Page<Account>> {
    require(viewer, Action::ManageAccounts)?;
    let after = cursor.and_then(|c| c.parse().ok());
    let rows = repo::accounts(&mut *db.acquire().await?, after, PAGE as i64 + 1).await?;
    Ok(Page::of(rows, |row| row.id.to_string()))
}

/// Admin and HR rights, and whether the account may sign in. Nobody changes their own.
pub async fn set_access(app: &App, viewer: &Viewer, target: Uuid, input: Access) -> Result<()> {
    require(viewer, Action::ManageAccounts)?;
    if target == viewer.user_id {
        return Err(Error::Conflict("own_account"));
    }
    let mut tx = app.db.begin().await?;
    // Two admins demoting each other take turns, and the second is no longer an admin.
    // So there is always one left.
    repo::lock_admins(&mut tx).await?;
    if !repo::is_active_admin(&mut tx, viewer.user_id).await? {
        return Err(Error::Forbidden);
    }
    let old = repo::lock_account(&mut tx, target)
        .await?
        .ok_or(Error::NotFound)?;
    let was_disabled = matches!(old.status, AccountStatus::Disabled);
    // The actor may be leaving: an admin who stays must remain.
    if old.is_admin
        && (!input.is_admin || input.disabled)
        && !leaving::others_stay(&mut tx, target).await?.0
    {
        return Err(Error::Conflict("last_admin"));
    }
    repo::set_access(&mut tx, target, &input).await?;
    if input.disabled {
        repo::delete_sessions(&mut tx, target).await?;
        repo::delete_tokens(&mut tx, target).await?;
    }
    let fields: Vec<_> = [
        ("is_admin", old.is_admin != input.is_admin),
        ("is_hr", old.is_hr != input.is_hr),
        ("disabled", was_disabled != input.disabled),
    ]
    .into_iter()
    .filter_map(|(name, differs)| differs.then_some(name))
    .collect();
    if !fields.is_empty() {
        let employee = repo::employee_of(&mut tx, target).await?;
        audit(&mut tx, viewer.user_id, "user.access", employee, &fields).await?;
    }
    // New HR rights are told to everyone who holds them.
    if input.is_hr && !old.is_hr {
        let holders = repo::hr_addresses(&mut tx).await?;
        let to: Vec<_> = holders
            .iter()
            .map(|(id, e, l)| (*id, e.as_str(), *l))
            .collect();
        let values = [("email", old.email.as_str())];
        tell(&mut tx, app, "hr_granted", "/activity", &to, &values).await?;
    }
    Ok(tx.commit().await?)
}

/// The cookie holds the token; the database only its hash.
async fn start_session(db: &mut PgConnection, user: Uuid) -> Result<String> {
    let token = random_token();
    repo::insert_session(db, &digest(&token), user).await?;
    Ok(token)
}

fn random_token() -> String {
    rand::random::<[u8; 32]>()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn digest(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

pub fn argon(password: &str) -> anyhow::Result<String> {
    let hash = Argon2::default()
        .hash_password(password.as_bytes())
        .map_err(|error| anyhow::anyhow!("hashing: {error}"))?;
    Ok(hash.to_string())
}

async fn hash(password: String) -> Result<String> {
    Ok(blocking(move || argon(&password)).await??)
}

/// An unknown email costs the same time as a wrong password.
async fn verify(password: String, hash: Option<String>) -> Result<bool> {
    static DUMMY: LazyLock<String> = LazyLock::new(|| argon("nobody").expect("hashing"));
    blocking(move || {
        let known = hash.is_some();
        // Always run Argon2, then look at whether the account exists.
        let matches = PasswordHash::new(hash.as_deref().unwrap_or(&DUMMY)).is_ok_and(|hash| {
            Argon2::default()
                .verify_password(password.as_bytes(), &hash)
                .is_ok()
        });
        matches && known
    })
    .await
}

/// Argon2 takes long enough to hold up other requests, so it runs on its own thread.
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T> {
    let place = ARGON.acquire().await.map_err(anyhow::Error::from)?;
    // Held by the work itself, which runs on even if the request is dropped.
    tokio::task::spawn_blocking(move || {
        let _place = place;
        work()
    })
    .await
    .map_err(|error| Error::Internal(error.into()))
}
