//! Sends the outbox and sweeps out what has expired or grown old. Safe with several instances.

use std::time::Duration;

use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{Mailbox, header::ContentType},
};
use sqlx::PgPool;

use crate::{
    model::events::Email,
    repository::{auth, events as repo},
};

pub struct Smtp {
    pub transport: AsyncSmtpTransport<Tokio1Executor>,
    pub from: Mailbox,
}

impl Smtp {
    async fn send(&self, email: Email) -> Result<(), String> {
        let message = Message::builder()
            .from(self.from.clone())
            .to(email.to_address.parse().map_err(|e| format!("{e}"))?)
            .subject(email.subject)
            .header(ContentType::TEXT_PLAIN)
            .body(email.body)
            .map_err(|e| e.to_string())?;
        self.transport
            .send(message)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

/// Sends every email that is due. Each stays locked while it is sent, so that another
/// worker does not send it too.
pub async fn send_due<F>(db: &PgPool, send: impl Fn(Email) -> F) -> sqlx::Result<()>
where
    F: Future<Output = Result<(), String>>,
{
    loop {
        let mut tx = db.begin().await?;
        let Some(email) = repo::next_email(&mut tx).await? else {
            return Ok(());
        };
        let id = email.id;
        match send(email).await {
            Ok(()) => repo::email_sent(&mut tx, id).await?,
            Err(error) => {
                tracing::warn!("email not sent: {error}");
                repo::email_failed(&mut tx, id, &error).await?;
            }
        }
        tx.commit().await?;
    }
}

pub async fn run(db: PgPool, smtp: Option<Smtp>) {
    let mut tick = tokio::time::interval(Duration::from_secs(5));
    loop {
        tick.tick().await;
        if let Err(error) = turn(&db, smtp.as_ref()).await {
            tracing::error!("worker: {error}");
        }
    }
}

async fn turn(db: &PgPool, smtp: Option<&Smtp>) -> sqlx::Result<()> {
    let mut connection = db.acquire().await?;
    auth::delete_expired(&mut connection).await?;
    repo::delete_old_notifications(&mut connection).await?;
    drop(connection);
    match smtp {
        Some(smtp) => send_due(db, |email| smtp.send(email)).await,
        None => Ok(()),
    }
}
