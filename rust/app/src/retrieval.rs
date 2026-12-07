use std::{
    ffi::{c_char, c_int},
    sync::OnceLock,
};

use libsqlite3_sys::{sqlite3, sqlite3_api_routines};
use sqlite_vec as _;
use sqlx::{Sqlite, SqlitePool, Transaction};

use crate::db::DbError;

// SAFETY: This declaration matches the sqlite-vec C entry point linked by the sqlite_vec crate.
unsafe extern "C" {
    fn sqlite3_vec_init(
        db: *mut sqlite3,
        error: *mut *mut c_char,
        api: *const sqlite3_api_routines,
    ) -> c_int;
}

pub(crate) fn register() -> Result<(), DbError> {
    static REGISTRATION: OnceLock<c_int> = OnceLock::new();
    let result = REGISTRATION.get_or_init(|| {
        // SAFETY: sqlite-vec exports this C entry point with the SQLite extension ABI.
        // SQLite invokes it with its own pointers on new connections.
        unsafe { libsqlite3_sys::sqlite3_auto_extension(Some(sqlite3_vec_init)) }
    });
    if *result == libsqlite3_sys::SQLITE_OK {
        Ok(())
    } else {
        Err(DbError::Vector)
    }
}

#[derive(sqlx::FromRow, serde::Serialize)]
pub struct Source {
    pub path: String,
    pub line_start: i64,
    pub line_end: i64,
    pub content: String,
}

pub struct VectorChunk {
    pub source: Source,
    pub embedding: Vec<f32>,
}

fn blob(values: &[f32]) -> Vec<u8> {
    values.iter().flat_map(|x| x.to_ne_bytes()).collect()
}

pub async fn indexed(
    db: &SqlitePool,
    name: &str,
    sha: &str,
    model: &str,
    host_id: i64,
) -> Result<bool, DbError> {
    let present = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM indexed_commits JOIN repositories USING(full_name) WHERE full_name = ? AND commit_sha = ? AND model = ? AND host_id = ?)",
    ).bind(name).bind(sha).bind(model).bind(host_id).fetch_one(db).await?;
    Ok(present)
}

pub async fn previous_index(
    db: &SqlitePool,
    name: &str,
    model: &str,
    host_id: i64,
) -> Result<Option<String>, DbError> {
    Ok(sqlx::query_scalar(
        "SELECT commit_sha FROM indexed_commits AS i JOIN repositories USING(full_name)
         WHERE full_name = ? AND model = ? AND host_id = ? ORDER BY i.rowid DESC LIMIT 1",
    )
    .bind(name)
    .bind(model)
    .bind(host_id)
    .fetch_optional(db)
    .await?)
}

pub async fn cached_files(
    db: &SqlitePool,
    name: &str,
    sha: &str,
    model: &str,
) -> Result<Vec<(String, String, i64)>, DbError> {
    Ok(sqlx::query_as(
        "SELECT path, content, MIN(line_start) FROM chunks
         WHERE full_name = ? AND commit_sha = ? AND model = ? GROUP BY path",
    )
    .bind(name)
    .bind(sha)
    .bind(model)
    .fetch_all(db)
    .await?)
}

pub async fn reuse_file(
    transaction: &mut Transaction<'_, Sqlite>,
    name: &str,
    previous: &str,
    current: &str,
    model: &str,
    path: &str,
) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO chunks
         SELECT full_name, ?, model, path, line_start, line_end, content, embedding FROM chunks
         WHERE full_name = ? AND commit_sha = ? AND model = ? AND path = ?",
    )
    .bind(current)
    .bind(name)
    .bind(previous)
    .bind(model)
    .bind(path)
    .execute(&mut **transaction)
    .await?;
    Ok(())
}

pub async fn store(
    transaction: &mut Transaction<'_, Sqlite>,
    name: &str,
    sha: &str,
    model: &str,
    chunks: Vec<VectorChunk>,
    retained_paths: &[String],
) -> Result<(), DbError> {
    sqlx::query(
        "DELETE FROM chunks WHERE full_name = ? AND commit_sha = ? AND model = ?
        AND path NOT IN (SELECT value FROM json_each(?))",
    )
    .bind(name)
    .bind(sha)
    .bind(model)
    .bind(serde_json::json!(retained_paths).to_string())
    .execute(&mut **transaction)
    .await?;
    for chunk in chunks {
        sqlx::query("INSERT INTO chunks VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(name)
            .bind(sha)
            .bind(model)
            .bind(chunk.source.path)
            .bind(chunk.source.line_start)
            .bind(chunk.source.line_end)
            .bind(chunk.source.content)
            .bind(blob(&chunk.embedding))
            .execute(&mut **transaction)
            .await?;
    }
    sqlx::query("INSERT OR IGNORE INTO indexed_commits VALUES (?, ?, ?)")
        .bind(name)
        .bind(sha)
        .bind(model)
        .execute(&mut **transaction)
        .await?;
    Ok(())
}

pub async fn nearest(
    db: &SqlitePool,
    name: &str,
    sha: &str,
    model: &str,
    query: &[f32],
    host_id: i64,
    limit: u32,
) -> Result<Vec<Source>, DbError> {
    let vectors = blob(query);
    let sources = sqlx::query_as(
        "SELECT path, line_start, line_end, content FROM chunks JOIN repositories USING(full_name)
         WHERE full_name = ? AND commit_sha = ? AND model = ? AND host_id = ?
         AND length(embedding) = length(?)
         ORDER BY vec_distance_cosine(embedding, ?), path, line_start LIMIT ?",
    )
    .bind(name)
    .bind(sha)
    .bind(model)
    .bind(host_id)
    .bind(&vectors)
    .bind(&vectors)
    .bind(limit)
    .fetch_all(db)
    .await?;
    Ok(sources)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{open, set_repository};

    #[tokio::test]
    async fn nearest_filters_repository_commit_and_model_and_keeps_citations() {
        let directory = tempfile::tempdir().unwrap();
        let db = open(&directory.path().join("retrieval.db")).await.unwrap();
        for name in ["one/repo", "other/repo"] {
            set_repository(&db, name, 1, Some("abc")).await.unwrap();
        }
        let mut transaction = db.begin().await.unwrap();
        for (name, sha, model, file) in [
            ("one/repo", "abc", "model", "README.md"),
            ("one/repo", "def", "model", "old.md"),
            ("one/repo", "abc", "other-model", "other-model.md"),
            ("other/repo", "abc", "model", "other-repo.md"),
        ] {
            store(
                &mut transaction,
                name,
                sha,
                model,
                vec![VectorChunk {
                    source: Source {
                        path: file.into(),
                        line_start: 2,
                        line_end: 5,
                        content: "fixture".into(),
                    },
                    embedding: vec![1.0, 0.0],
                }],
                &[],
            )
            .await
            .unwrap();
        }
        transaction.commit().await.unwrap();
        let sources = nearest(&db, "one/repo", "abc", "model", &[1.0, 0.0], 1, 1)
            .await
            .unwrap();
        assert_eq!(sources.len(), 1);
        assert_eq!(
            (
                &*sources[0].path,
                sources[0].line_start,
                sources[0].line_end
            ),
            ("README.md", 2, 5)
        );
    }
}
