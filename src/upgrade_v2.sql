-- Additive migration. Original reviews and rules keep their IDs.
CREATE TABLE capture_settings(
    project TEXT PRIMARY KEY NOT NULL,
    mode TEXT NOT NULL CHECK(mode IN ('feedback','artifacts'))
) STRICT;

CREATE TABLE observations(
    seq INTEGER PRIMARY KEY, id TEXT UNIQUE NOT NULL,
    project TEXT NOT NULL, kind TEXT NOT NULL, audience TEXT NOT NULL, channel TEXT NOT NULL,
    aspect TEXT NOT NULL, user_reply TEXT NOT NULL, hypothesis TEXT NOT NULL,
    origin TEXT NOT NULL, event_key TEXT NOT NULL, parent_id TEXT REFERENCES observations(id) ON DELETE RESTRICT,
    review_id TEXT UNIQUE REFERENCES reviews(id) ON DELETE CASCADE,
    original TEXT REFERENCES assets(id), revised TEXT REFERENCES assets(id),
    change_note TEXT, created TEXT NOT NULL, revised_at TEXT,
    UNIQUE(project,event_key), CHECK((change_note IS NULL)=(revised_at IS NULL))
) STRICT;
CREATE INDEX obs_scope ON observations(project,kind,audience,channel,seq DESC);
CREATE INDEX obs_by_project ON observations(project,seq DESC);
CREATE INDEX obs_parent ON observations(parent_id);
CREATE INDEX obs_original ON observations(original);
CREATE INDEX obs_revised ON observations(revised);

CREATE TABLE evidence(
    preference_id TEXT NOT NULL REFERENCES preferences(id) ON DELETE CASCADE,
    observation_id TEXT NOT NULL REFERENCES observations(id) ON DELETE RESTRICT,
    PRIMARY KEY(preference_id,observation_id)
) STRICT;
CREATE INDEX evidence_source ON evidence(observation_id);

ALTER TABLE preferences ADD COLUMN valid_until TEXT;
ALTER TABLE preferences ADD COLUMN supersedes TEXT;
ALTER TABLE preferences ADD COLUMN retired_by TEXT;
CREATE VIEW active_rules AS SELECT * FROM preferences WHERE state='confirmed'
    AND retired_by IS NULL AND (valid_until IS NULL OR valid_until>=date('now'));

-- Vectors are optional, supplied by the host and never echoed back.
CREATE TABLE embeddings(
    ref_id TEXT NOT NULL REFERENCES refs(id) ON DELETE CASCADE,
    model TEXT NOT NULL, dims INTEGER NOT NULL CHECK(dims BETWEEN 2 AND 4096),
    vector BLOB NOT NULL CHECK(length(vector)=dims*4),
    PRIMARY KEY(ref_id,model)
) STRICT;
CREATE INDEX embedding_space ON embeddings(model,dims,ref_id);
PRAGMA user_version=2;
