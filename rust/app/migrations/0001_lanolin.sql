CREATE TABLE repositories (
    full_name TEXT PRIMARY KEY NOT NULL,
    host_id INTEGER NOT NULL,
    head_sha TEXT
) STRICT;

CREATE TABLE metadata (
    full_name TEXT NOT NULL REFERENCES repositories(full_name) ON DELETE CASCADE,
    commit_sha TEXT NOT NULL,
    description TEXT NOT NULL,
    tags_json TEXT NOT NULL CHECK (json_valid(tags_json) AND json_type(tags_json) = 'array'),
    PRIMARY KEY (full_name, commit_sha)
) STRICT;

CREATE TABLE jobs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    full_name TEXT NOT NULL REFERENCES repositories(full_name) ON DELETE CASCADE,
    commit_sha TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('mirror', 'metadata', 'index')),
    attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    available_at INTEGER NOT NULL,
    lease_until INTEGER,
    state TEXT NOT NULL DEFAULT 'queued' CHECK (state IN ('queued', 'running', 'done', 'failed')),
    CHECK ((state = 'running') = (lease_until IS NOT NULL)),
    UNIQUE (full_name, commit_sha, kind)
) STRICT;

CREATE INDEX jobs_ready ON jobs(kind, state, available_at, lease_until);
