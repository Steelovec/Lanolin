use sqlx::SqlitePool;

use crate::db::DbError;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Mirror,
    Metadata,
    Index,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Mirror => "mirror",
            Self::Metadata => "metadata",
            Self::Index => "index",
        }
    }
}

#[derive(sqlx::FromRow)]
pub struct Job {
    pub id: i64,
    pub full_name: String,
    pub host_id: i64,
    pub commit_sha: String,
    pub attempts: i64,
}

pub async fn enqueue(
    pool: &SqlitePool,
    kind: Kind,
    full_name: &str,
    commit_sha: &str,
    now: i64,
) -> Result<(), DbError> {
    let mut connection = pool.acquire().await?;
    enqueue_on(&mut connection, kind, full_name, commit_sha, now).await
}

async fn enqueue_on(
    connection: &mut sqlx::SqliteConnection,
    kind: Kind,
    full_name: &str,
    commit_sha: &str,
    now: i64,
) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO jobs(full_name, commit_sha, kind, available_at) VALUES (?, ?, ?, ?)
        ON CONFLICT(full_name, commit_sha, kind) DO UPDATE SET
          state = 'queued', available_at = excluded.available_at, lease_until = NULL, attempts = 0
        WHERE jobs.state = 'failed' OR (jobs.state = 'done' AND jobs.kind IN ('mirror', 'index'))",
    )
    .bind(full_name)
    .bind(commit_sha)
    .bind(kind.name())
    .bind(now)
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn claim(pool: &SqlitePool, kind: Kind, now: i64) -> Result<Option<Job>, DbError> {
    let lease = now.saturating_add(900);
    let next = sqlx::query_as(
        "UPDATE jobs SET state = 'running', attempts = attempts + 1, lease_until = ?
         WHERE id = (SELECT id FROM jobs WHERE kind = ? AND
           ((state = 'queued' AND available_at <= ?) OR (state = 'running' AND lease_until <= ?))
           AND (kind = 'mirror' OR commit_sha =
             (SELECT head_sha FROM repositories WHERE repositories.full_name = jobs.full_name))
           ORDER BY CASE WHEN kind = 'mirror' THEN id ELSE 0 END,
                    attempts > 0, available_at DESC, id DESC LIMIT 1)
         RETURNING id, full_name, commit_sha, attempts,
           (SELECT host_id FROM repositories WHERE repositories.full_name = jobs.full_name) AS host_id",
    )
    .bind(lease)
    .bind(kind.name())
    .bind(now)
    .bind(now)
    .fetch_optional(pool)
    .await?;
    Ok(next)
}

#[derive(Clone, Copy, Debug)]
pub enum Outcome {
    Done,
    Retry,
    Failed,
}

pub async fn settle(
    pool: &SqlitePool,
    job: &Job,
    outcome: Outcome,
    now: i64,
) -> Result<bool, DbError> {
    let (state, at) = match outcome {
        Outcome::Done => ("done", now),
        Outcome::Failed => ("failed", now),
        Outcome::Retry => ("queued", now.saturating_add(1 << job.attempts.clamp(1, 8))),
    };
    let written = sqlx::query(
        "UPDATE jobs SET state = ?, available_at = ?, lease_until = NULL
         WHERE id = ? AND attempts = ? AND state = 'running'",
    )
    .bind(state)
    .bind(at)
    .bind(job.id)
    .bind(job.attempts)
    .execute(pool)
    .await?;
    Ok(written.rows_affected() == 1)
}

/// Queue one explicit pull-mirror sync. Pending requests for the same repository coalesce.
pub async fn request_mirror(pool: &SqlitePool, full_name: &str, now: i64) -> Result<(), DbError> {
    enqueue(pool, Kind::Mirror, full_name, "", now).await
}

pub async fn request_mirror_on(
    connection: &mut sqlx::SqliteConnection,
    full_name: &str,
    now: i64,
) -> Result<(), DbError> {
    enqueue_on(connection, Kind::Mirror, full_name, "", now).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{open, set_repository};

    #[tokio::test]
    async fn newest_head_wins_even_if_queued_first() {
        let directory = tempfile::tempdir().unwrap();
        let db = open(&directory.path().join("jobs.db")).await.unwrap();
        for (repo, sha, date) in [("one/new", "new", 30), ("one/old", "old", 20)] {
            set_repository(&db, repo, 1, Some(sha)).await.unwrap();
            enqueue(&db, Kind::Index, repo, sha, date).await.unwrap();
        }
        enqueue(&db, Kind::Index, "one/old", "stale", 40)
            .await
            .unwrap();
        let job = claim(&db, Kind::Index, 40).await.unwrap().unwrap();
        assert_eq!(job.commit_sha, "new");
        let job = claim(&db, Kind::Index, 40).await.unwrap().unwrap();
        assert_eq!(job.commit_sha, "old");
    }

    #[tokio::test]
    async fn mirror_claims_are_exclusive_and_retry_after_backoff() {
        let directory = tempfile::tempdir().unwrap();
        let db = open(&directory.path().join("jobs.db")).await.unwrap();
        set_repository(&db, "one/repo", 1, None).await.unwrap();
        request_mirror(&db, "one/repo", 10).await.unwrap();
        request_mirror(&db, "one/repo", 10).await.unwrap();

        let (left, right) =
            tokio::join!(claim(&db, Kind::Mirror, 10), claim(&db, Kind::Mirror, 10));
        let claims: Vec<_> = [left.unwrap(), right.unwrap()]
            .into_iter()
            .flatten()
            .collect();
        assert_eq!(claims.len(), 1);
        assert!(settle(&db, &claims[0], Outcome::Retry, 10).await.unwrap());
        assert!(claim(&db, Kind::Mirror, 11).await.unwrap().is_none());

        let second = claim(&db, Kind::Mirror, 12).await.unwrap().unwrap();
        assert_eq!(second.attempts, 2);
        let recovered = claim(&db, Kind::Mirror, 912).await.unwrap().unwrap();
        assert!(!settle(&db, &second, Outcome::Done, 912).await.unwrap());
        assert!(settle(&db, &recovered, Outcome::Done, 912).await.unwrap());
        assert!(claim(&db, Kind::Mirror, 912).await.unwrap().is_none());
        request_mirror(&db, "one/repo", 913).await.unwrap();
        assert!(claim(&db, Kind::Mirror, 913).await.unwrap().is_some());
    }
}
