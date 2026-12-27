-- application_id = 0x54515559 (TQUY). Migrations run in an IMMEDIATE transaction.
CREATE TABLE assets (
    id TEXT PRIMARY KEY, mime TEXT NOT NULL, bytes INTEGER NOT NULL CHECK(bytes > 0),
    width INTEGER, height INTEGER, created TEXT NOT NULL,
    thumb BLOB, body BLOB NOT NULL CHECK(length(body)=bytes)
) STRICT;

CREATE TABLE sessions (
    id TEXT PRIMARY KEY, project TEXT NOT NULL, title TEXT NOT NULL, kind TEXT NOT NULL,
    goal TEXT NOT NULL, brief TEXT NOT NULL CHECK(json_valid(brief)),
    state TEXT NOT NULL CHECK(state IN ('drafting','pending','revising','finalized')),
    round INTEGER NOT NULL CHECK(round>0), winner TEXT,
    created TEXT NOT NULL, updated TEXT NOT NULL, revision INTEGER NOT NULL DEFAULT 1,
    CHECK((state='finalized') = (winner IS NOT NULL))
) STRICT;
CREATE INDEX sessions_recent ON sessions(updated DESC,id DESC);
CREATE INDEX sessions_project ON sessions(project,updated DESC,id DESC);

CREATE TABLE candidates (
    id TEXT PRIMARY KEY, session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    round INTEGER NOT NULL, asset_id TEXT NOT NULL REFERENCES assets(id),
    title TEXT NOT NULL, intent TEXT NOT NULL, lineage TEXT NOT NULL CHECK(json_valid(lineage)),
    created TEXT NOT NULL, UNIQUE(session_id,round,asset_id)
) STRICT;
CREATE INDEX candidates_asset ON candidates(asset_id);

CREATE TABLE reviews (
    id TEXT PRIMARY KEY, session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    round INTEGER NOT NULL, blind INTEGER NOT NULL CHECK(blind IN(0,1)),
    ordered_ids TEXT NOT NULL CHECK(json_valid(ordered_ids)), question TEXT NOT NULL,
    result TEXT CHECK(json_valid(result)), created TEXT NOT NULL, decided TEXT,
    UNIQUE(session_id,round), CHECK((result IS NULL) = (decided IS NULL))
) STRICT;
CREATE INDEX reviews_pending ON reviews(created DESC) WHERE decided IS NULL;

CREATE TABLE refs (
    seq INTEGER PRIMARY KEY, id TEXT UNIQUE NOT NULL, project TEXT NOT NULL, kind TEXT NOT NULL, title TEXT NOT NULL,
    source TEXT NOT NULL, notes TEXT NOT NULL, tags TEXT NOT NULL CHECK(json_valid(tags)),
    asset_id TEXT NOT NULL REFERENCES assets(id), created TEXT NOT NULL
) STRICT;
CREATE INDEX refs_scope ON refs(project,kind,created DESC,id DESC);
CREATE INDEX refs_asset ON refs(asset_id);
CREATE TABLE annotations (
    id INTEGER PRIMARY KEY, ref_id TEXT NOT NULL REFERENCES refs(id) ON DELETE CASCADE,
    detail TEXT NOT NULL CHECK(json_valid(detail)), created TEXT NOT NULL
) STRICT;
CREATE INDEX notes_ref ON annotations(ref_id,id);

-- Search indexes intentionally omit raw file contents.
CREATE VIRTUAL TABLE ref_search USING fts5(terms,tokenize='unicode61');
CREATE TRIGGER refs_delete AFTER DELETE ON refs BEGIN
    DELETE FROM ref_search WHERE rowid=old.rowid;
END;

CREATE TABLE preferences (
    seq INTEGER PRIMARY KEY, id TEXT UNIQUE NOT NULL, project TEXT NOT NULL, kind TEXT NOT NULL, aspect TEXT NOT NULL,
    rule TEXT NOT NULL, reason TEXT NOT NULL, exceptions TEXT NOT NULL, audience TEXT NOT NULL,
    channel TEXT NOT NULL, polarity TEXT NOT NULL CHECK(polarity IN ('prefer','avoid')),
    review_id TEXT REFERENCES reviews(id) ON DELETE RESTRICT,
    state TEXT NOT NULL CHECK(state IN ('proposed','confirmed')),
    created TEXT NOT NULL, confirmed TEXT, CHECK((state='confirmed')=(confirmed IS NOT NULL))
) STRICT;
CREATE INDEX prefs_recall ON preferences(state,project,kind,confirmed DESC);
CREATE INDEX prefs_evidence ON preferences(review_id);
CREATE UNIQUE INDEX prefs_unique ON preferences(project,kind,aspect,rule,audience,channel,polarity);
CREATE VIRTUAL TABLE pref_search USING fts5(terms,tokenize='unicode61');
CREATE TRIGGER prefs_delete AFTER DELETE ON preferences BEGIN
    DELETE FROM pref_search WHERE rowid=old.seq;
END;
PRAGMA application_id=0x54515559;
PRAGMA user_version=1;
