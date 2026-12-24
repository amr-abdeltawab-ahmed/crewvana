//! Departments and positions: the same shape in two tables.

use sqlx::{AssertSqlSafe, PgConnection};
use uuid::Uuid;

use crate::model::org::{OrgUnit, OrgUnitInput};

type Result<T> = sqlx::Result<T>;

#[derive(Clone, Copy)]
pub enum Kind {
    Department,
    Position,
}

impl Kind {
    fn table(self) -> &'static str {
        match self {
            Kind::Department => "departments",
            Kind::Position => "positions",
        }
    }

    /// The column that holds the name; its Arabic one ends in `_ar`.
    fn column(self) -> &'static str {
        match self {
            Kind::Department => "name",
            Kind::Position => "title",
        }
    }

    /// What `OrgUnit` is read from.
    fn columns(self) -> String {
        let column = self.column();
        format!("id, {column} AS name, {column}_ar AS name_ar")
    }
}

pub async fn list(db: &mut PgConnection, kind: Kind) -> Result<Vec<OrgUnit>> {
    let (columns, table) = (kind.columns(), kind.table());
    let sql = format!(
        "SELECT {columns} FROM {table} ORDER BY lower({}), id",
        kind.column()
    );
    sqlx::query_as(AssertSqlSafe(sql)).fetch_all(db).await
}

/// Reads one and holds it until the end of the transaction.
pub async fn lock(db: &mut PgConnection, kind: Kind, id: Uuid) -> Result<Option<OrgUnit>> {
    let (columns, table) = (kind.columns(), kind.table());
    let sql = format!("SELECT {columns} FROM {table} WHERE id = $1 FOR UPDATE");
    sqlx::query_as(AssertSqlSafe(sql))
        .bind(id)
        .fetch_optional(db)
        .await
}

pub async fn insert(db: &mut PgConnection, kind: Kind, input: &OrgUnitInput) -> Result<OrgUnit> {
    let (columns, table, column) = (kind.columns(), kind.table(), kind.column());
    let sql =
        format!("INSERT INTO {table} ({column}, {column}_ar) VALUES ($1, $2) RETURNING {columns}");
    sqlx::query_as(AssertSqlSafe(sql))
        .bind(&input.name)
        .bind(&input.name_ar)
        .fetch_one(db)
        .await
}

pub async fn update(
    db: &mut PgConnection,
    kind: Kind,
    id: Uuid,
    input: &OrgUnitInput,
) -> Result<OrgUnit> {
    let (columns, table, column) = (kind.columns(), kind.table(), kind.column());
    let sql = format!(
        "UPDATE {table} SET {column} = $2, {column}_ar = $3 WHERE id = $1 RETURNING {columns}"
    );
    sqlx::query_as(AssertSqlSafe(sql))
        .bind(id)
        .bind(&input.name)
        .bind(&input.name_ar)
        .fetch_one(db)
        .await
}

/// Whether there was one to delete. The database refuses one that is in use.
pub async fn delete(db: &mut PgConnection, kind: Kind, id: Uuid) -> Result<bool> {
    let sql = format!("DELETE FROM {} WHERE id = $1", kind.table());
    let done = sqlx::query(AssertSqlSafe(sql)).bind(id).execute(db).await?;
    Ok(done.rows_affected() > 0)
}
