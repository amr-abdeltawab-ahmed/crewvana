//! The audit log, notifications and the outbox. All are written inside the transaction of what
//! happened.

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use super::{
    Error, Result,
    access::{Action, Viewer, require},
    i18n,
};
use crate::{
    App,
    model::{Locale, PAGE, Page, events::*},
    repository::events as repo,
};

/// `fields` are names, never values.
pub async fn audit(
    db: &mut PgConnection,
    actor: Uuid,
    action: &str,
    employee: Option<Uuid>,
    fields: &[&str],
) -> Result<()> {
    Ok(repo::insert_audit(db, actor, action, employee, employee, fields).await?)
}

/// For what has an id of its own.
pub async fn audit_entity(
    db: &mut PgConnection,
    actor: Uuid,
    action: &str,
    employee: Option<Uuid>,
    id: Uuid,
    fields: &[&str],
) -> Result<()> {
    Ok(repo::insert_audit(db, actor, action, employee, Some(id), fields).await?)
}

pub async fn audit_page(
    db: &PgPool,
    viewer: &Viewer,
    cursor: Option<&str>,
) -> Result<Page<AuditEntry>> {
    require(viewer, Action::ViewAudit)?;
    let before = cursor.and_then(|c| c.parse().ok());
    let rows = repo::audit(&mut *db.acquire().await?, before, PAGE as i64 + 1).await?;
    Ok(Page::of(rows, |row| row.id.to_string()))
}

/// Queues `email_<kind>` in the recipient's language; the worker sends it.
pub async fn queue_email(
    db: &mut PgConnection,
    locale: Locale,
    to: &str,
    kind: &str,
    values: &[(&str, &str)],
) -> Result<()> {
    let text = |part: &str| {
        let template = i18n::t(locale, &format!("email_{kind}_{part}")).to_owned();
        values.iter().fold(template, |text, (name, value)| {
            text.replace(&format!("{{{name}}}"), value)
        })
    };
    Ok(repo::insert_email(db, to, &text("subject"), &text("body")).await?)
}

/// An account to tell: its id, and where and in what language an email goes.
pub type Recipient<'a> = (Uuid, &'a str, Locale);

/// A person's account, if they can sign in and did not do it themselves.
pub fn recipient(
    user: Option<Uuid>,
    email: Option<&str>,
    locale: Option<Locale>,
    actor: Uuid,
) -> Option<Recipient<'_>> {
    Some((user.filter(|user| *user != actor)?, email?, locale?))
}

/// A notification for each, and an email where mail is set up. The values make both texts:
/// names, dates and addresses only, never a leave type, a note or an amount.
pub async fn tell(
    db: &mut PgConnection,
    app: &App,
    kind: &str,
    page: &str,
    to: &[Recipient<'_>],
    values: &[(&str, &str)],
) -> Result<()> {
    let link = format!("{}{page}", app.config.url);
    let mut mailed = values.to_vec();
    mailed.push(("link", &link));
    for (user, email, locale) in to {
        repo::insert_notification(db, *user, kind, values, page).await?;
        if app.config.mail {
            queue_email(db, *locale, email, kind, &mailed).await?;
        }
    }
    Ok(())
}

pub async fn notifications(db: &PgPool, viewer: &Viewer) -> Result<Notifications> {
    let db = &mut *db.acquire().await?;
    Ok(Notifications {
        unread: repo::unread(db, viewer.user_id).await?,
        items: repo::notifications(db, viewer.user_id).await?,
    })
}

/// Only one's own: another's is as unknown as none.
pub async fn mark_read(db: &PgPool, viewer: &Viewer, input: ReadInput) -> Result<()> {
    let db = &mut *db.acquire().await?;
    if !repo::has_notification(db, viewer.user_id, input.id).await? {
        return Err(Error::NotFound);
    }
    Ok(repo::mark_read(db, viewer.user_id, input.id, input.and_older).await?)
}
