//! Employee documents: PDF, PNG or JPEG of at most 10 MiB.

use std::time::Duration;

use axum::body::{Body, to_bytes};
use sqlx::{PgConnection, PgPool};
use tokio::{sync::Semaphore, time::timeout};
use uuid::Uuid;

use super::{
    Error, Problems, Result,
    access::{Action, Grant, Viewer, grant},
    check,
    events::{audit, audit_entity},
};
use crate::{model::documents::*, repository::documents as repo};

const MAX_SIZE: usize = 10 * 1024 * 1024;
const MOST_FILES: i64 = 200;
const CATEGORIES: [&str; 4] = ["contract", "identity", "medical", "other"];
/// Each upload is held in memory whole, so only a few are taken in at once.
static UPLOADS: Semaphore = Semaphore::const_new(4);
/// A client slower than this loses its place.
const UPLOAD_TIME: Duration = Duration::from_secs(120);

/// The type and extension, told by the first bytes; what the client calls it is not asked.
fn kind(content: &[u8]) -> Option<(&'static str, &'static str)> {
    match content {
        [b'%', b'P', b'D', b'F', b'-', ..] => Some(("application/pdf", "pdf")),
        [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', ..] => Some(("image/png", "png")),
        [0xff, 0xd8, 0xff, ..] => Some(("image/jpeg", "jpg")),
        _ => None,
    }
}

/// No paths, and nothing that shows a name other than it is.
fn hidden(c: char) -> bool {
    c.is_control() || matches!(c, '/' | '\\' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

pub async fn list(db: &PgPool, viewer: &Viewer, employee: Uuid) -> Result<Vec<EmployeeDocument>> {
    let mut tx = db.begin().await?;
    let grant = grant(&mut tx, viewer, Action::ViewDocuments, employee).await?;
    let rows = repo::list(&mut tx, &grant, grant.also(viewer, Action::EditDocuments)).await?;
    if !grant.own() {
        audit(
            &mut tx,
            viewer.user_id,
            "documents.viewed",
            Some(employee),
            &[],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(rows)
}

/// The body is read only once the viewer may add to this record, and no connection is held
/// while it arrives.
pub async fn add(
    db: &PgPool,
    viewer: &Viewer,
    employee: Uuid,
    mut input: NewDocument,
    body: Body,
) -> Result<EmployeeDocument> {
    grant(
        &mut *db.acquire().await?,
        viewer,
        Action::UploadDocument,
        employee,
    )
    .await?;
    // The others wait here, their bodies unread. The place is held until the file is stored,
    // and given back however this ends.
    let _place = UPLOADS.acquire().await.map_err(anyhow::Error::from)?;
    // Reading stops at the limit. A client that broke off gets no answer either way.
    let content = timeout(UPLOAD_TIME, to_bytes(body, MAX_SIZE))
        .await
        .map_err(|_| Error::Invalid([("file", "upload_too_slow")].into()))?
        .map_err(|_| Error::Invalid([("file", "file_too_large")].into()))?;

    let mut problems = Problems::new();
    if !CATEGORIES.contains(&input.category.as_str()) {
        problems.insert("category", "choice_unknown");
    }
    let found = kind(&content);
    if found.is_none() {
        problems.insert("file", "file_type");
    }
    input.name = input.name.trim().to_owned();
    if let Some((_, extension)) = found {
        let lower = input.name.to_lowercase();
        let fits = lower.ends_with(&format!(".{extension}"))
            || (extension == "jpg" && lower.ends_with(".jpeg"));
        if !input.name.is_empty() && !fits {
            input.name = format!("{}.{extension}", input.name);
        }
    }
    if !(1..=200).contains(&input.name.chars().count()) {
        problems.insert("name", "name_length");
    } else if input.name.contains(hidden) {
        problems.insert("name", "name_invalid");
    }
    check(problems)?;
    let (content_type, _) = found.ok_or(Error::BadRequest)?;

    let mut tx = db.begin().await?;
    // Not beside an erasure.
    super::payroll::hold(&mut tx).await?;
    let grant = grant(&mut tx, viewer, Action::UploadDocument, employee).await?;
    // What people add themselves, they can see.
    input.shared |= grant.own();
    if repo::lock_and_count(&mut tx, &grant).await? >= MOST_FILES {
        return Err(Error::Conflict("too_many_documents"));
    }
    let document = repo::insert(
        &mut tx,
        &grant,
        &input,
        content_type,
        &content,
        viewer.user_id,
    )
    .await?;
    audit_entity(
        &mut tx,
        viewer.user_id,
        "document.uploaded",
        Some(employee),
        document.id,
        &[],
    )
    .await?;
    tx.commit().await?;
    Ok(document)
}

/// A document the viewer may see; any other is not there.
async fn find(
    db: &mut PgConnection,
    viewer: &Viewer,
    id: Uuid,
) -> Result<(Grant, EmployeeDocument)> {
    let employee = repo::owner(db, id).await?.ok_or(Error::NotFound)?;
    let grant = grant(db, viewer, Action::ViewDocuments, employee).await?;
    let all = grant.also(viewer, Action::EditDocuments);
    let document = repo::get(db, &grant, id, all)
        .await?
        .ok_or(Error::NotFound)?;
    Ok((grant, document))
}

pub async fn download(db: &PgPool, viewer: &Viewer, id: Uuid) -> Result<File> {
    let mut tx = db.begin().await?;
    let (grant, document) = find(&mut tx, viewer, id).await?;
    let content = repo::content(&mut tx, &grant, id)
        .await?
        .ok_or(Error::NotFound)?;
    if !grant.own() {
        audit_entity(
            &mut tx,
            viewer.user_id,
            "document.downloaded",
            Some(grant.employee()),
            id,
            &[],
        )
        .await?;
    }
    tx.commit().await?;
    Ok(File {
        name: document.name,
        content_type: document.content_type,
        content,
    })
}

pub async fn delete(db: &PgPool, viewer: &Viewer, id: Uuid) -> Result<()> {
    let mut tx = db.begin().await?;
    let (grant, _) = find(&mut tx, viewer, id).await?;
    if !grant.also(viewer, Action::EditDocuments) {
        return Err(Error::Forbidden);
    }
    if !repo::delete(&mut tx, &grant, id).await? {
        return Err(Error::NotFound);
    }
    audit_entity(
        &mut tx,
        viewer.user_id,
        "document.deleted",
        Some(grant.employee()),
        id,
        &[],
    )
    .await?;
    Ok(tx.commit().await?)
}
