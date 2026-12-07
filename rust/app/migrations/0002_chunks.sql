CREATE TABLE chunks (
    full_name TEXT NOT NULL REFERENCES repositories(full_name) ON DELETE CASCADE,
    commit_sha TEXT NOT NULL,
    model TEXT NOT NULL,
    path TEXT NOT NULL,
    line_start INTEGER NOT NULL,
    line_end INTEGER NOT NULL,
    content TEXT NOT NULL,
    embedding BLOB NOT NULL,
    PRIMARY KEY (full_name, commit_sha, model, path, line_start)
) STRICT;

CREATE TABLE indexed_commits (
    full_name TEXT NOT NULL REFERENCES repositories(full_name) ON DELETE CASCADE,
    commit_sha TEXT NOT NULL,
    model TEXT NOT NULL,
    PRIMARY KEY (full_name, commit_sha, model)
) STRICT;
