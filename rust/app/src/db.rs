use std::{path::Path, time::Duration};

use sqlx::{
    SqlitePool,
    migrate::Migrator,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use thiserror::Error;

static MIGRATIONS: Migrator = sqlx::migrate!();

#[derive(Debug, Error)]
pub enum DbError {
    #[error("could not initialize sqlite-vec")]
    Vector,
    #[error("could not create the Lanolin database file")]
    File(#[from] std::io::Error),
    #[error("Lanolin database operation failed")]
    Query(#[from] sqlx::Error),
    #[error("Lanolin database migration failed")]
    Migration(#[from] sqlx::migrate::MigrateError),
}

pub async fn open(path: &Path) -> Result<SqlitePool, DbError> {
    crate::retrieval::register()?;
    #[cfg(unix)]
    create_private_file(path)?;
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .foreign_keys(true)
        .journal_mode(SqliteJournalMode::Wal)
        .busy_timeout(Duration::from_secs(5));
    let pool = SqlitePoolOptions::new().connect_with(options).await?;
    MIGRATIONS.run(&pool).await?;
    Ok(pool)
}

#[cfg(unix)]
fn create_private_file(path: &Path) -> Result<(), DbError> {
    use std::{fs::OpenOptions, io::ErrorKind, os::unix::fs::OpenOptionsExt};

    match OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
    {
        Ok(_) => Ok(()),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(error.into()),
    }
}

/// Cache state belongs to a repository identity. Names can be reused by the Git host.
pub async fn set_repository(
    pool: &SqlitePool,
    full_name: &str,
    host_id: i64,
    head_sha: Option<&str>,
) -> Result<(), DbError> {
    let mut transaction = pool.begin().await?;
    record_repository(&mut transaction, full_name, host_id, head_sha).await?;
    transaction.commit().await?;
    Ok(())
}

pub(crate) async fn record_repository(
    connection: &mut sqlx::SqliteConnection,
    full_name: &str,
    host_id: i64,
    head_sha: Option<&str>,
) -> Result<(), DbError> {
    forget_replaced_repository(connection, full_name, host_id).await?;
    sqlx::query(
        "INSERT INTO repositories (full_name, host_id, head_sha) VALUES (?, ?, ?)
                ON CONFLICT(full_name) DO UPDATE SET head_sha = excluded.head_sha",
    )
    .bind(full_name)
    .bind(host_id)
    .bind(head_sha)
    .execute(&mut *connection)
    .await?;
    Ok(())
}

pub(crate) async fn forget_replaced_repository(
    connection: &mut sqlx::SqliteConnection,
    full_name: &str,
    host_id: i64,
) -> Result<(), DbError> {
    sqlx::query("DELETE FROM repositories WHERE full_name = ? AND host_id <> ?")
        .bind(full_name)
        .bind(host_id)
        .execute(&mut *connection)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn migrations_preserve_metadata_and_scope_it_to_identity_and_commit() {
        let directory = tempfile::tempdir().unwrap();
        let db_path = directory.path().join("lanolin.db");
        let pool = open(&db_path).await.unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&db_path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        set_repository(&pool, "owner/name", 1, Some("commit-a"))
            .await
            .unwrap();
        sqlx::query("INSERT INTO metadata VALUES ('owner/name', 'commit-a', 'First', '[\"tag\"]')")
            .execute(&pool)
            .await
            .unwrap();
        set_repository(&pool, "owner/name", 1, Some("commit-b"))
            .await
            .unwrap();
        assert!(
            sqlx::query(
                "INSERT INTO metadata VALUES ('owner/missing', 'commit-a', 'Orphan', '[]')"
            )
            .execute(&pool)
            .await
            .is_err()
        );
        assert!(
            sqlx::query("INSERT INTO metadata VALUES ('owner/name', 'commit-b', 'Bad tags', '{}')")
                .execute(&pool)
                .await
                .is_err()
        );
        pool.close().await;

        let pool = open(&db_path).await.unwrap();
        let description: String =
            sqlx::query_scalar("SELECT description FROM metadata WHERE commit_sha = 'commit-a'")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(description, "First");
        set_repository(&pool, "owner/name", 2, Some("commit-a"))
            .await
            .unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM metadata")
                .fetch_one(&pool)
                .await
                .unwrap(),
            0
        );
    }
}
