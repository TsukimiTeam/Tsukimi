CREATE TABLE bridge_artifacts (
    sha256 TEXT PRIMARY KEY,
    version TEXT NOT NULL,
    source BLOB NOT NULL,
    pins TEXT NOT NULL CHECK (json_valid(pins)),
    installed_at INTEGER NOT NULL
);

CREATE TABLE instance_bridge (
    instance_id TEXT PRIMARY KEY REFERENCES instances(id),
    revision INTEGER NOT NULL DEFAULT 0,
    artifact_sha256 TEXT REFERENCES bridge_artifacts(sha256),
    previous_sha256 TEXT REFERENCES bridge_artifacts(sha256),
    enabled INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0,1)),
    advanced_monitoring INTEGER NOT NULL DEFAULT 1 CHECK (advanced_monitoring IN (0,1)),
    last_error_code TEXT
);

CREATE TABLE bridge_history (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    instance_id TEXT NOT NULL REFERENCES instances(id),
    session_id TEXT NOT NULL,
    timestamp INTEGER NOT NULL,
    kind TEXT NOT NULL,
    revision INTEGER NOT NULL,
    data TEXT NOT NULL CHECK (json_valid(data))
);
CREATE INDEX bridge_history_instance ON bridge_history(instance_id,seq);
CREATE UNIQUE INDEX bridge_history_revision ON bridge_history(instance_id,session_id,revision,kind);
