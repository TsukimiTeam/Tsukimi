CREATE TABLE schema_migrations (
    version INTEGER PRIMARY KEY,
    checksum TEXT NOT NULL,
    applied_at INTEGER NOT NULL
);

CREATE TABLE settings (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    revision INTEGER NOT NULL CHECK (revision >= 0),
    value TEXT NOT NULL CHECK (json_valid(value))
);

CREATE TABLE instances (
    position INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    framework TEXT NOT NULL,
    project_path TEXT NOT NULL UNIQUE,
    overrides TEXT NOT NULL CHECK (json_valid(overrides)),
    desired_state TEXT NOT NULL CHECK (desired_state IN ('stopped', 'running')),
    observed_state TEXT NOT NULL CHECK (observed_state IN ('unknown', 'starting', 'running', 'stopping', 'stopped', 'failed', 'backoff')),
    bridge_connectivity TEXT NOT NULL CHECK (bridge_connectivity IN ('unavailable', 'connecting', 'ready', 'stale', 'incompatible')),
    created_at INTEGER NOT NULL
);

CREATE TABLE environments (
    id TEXT PRIMARY KEY,
    provider TEXT NOT NULL,
    version TEXT NOT NULL,
    target TEXT NOT NULL,
    location TEXT NOT NULL,
    ownership TEXT NOT NULL CHECK (ownership IN ('managed', 'system', 'custom', 'external')),
    created_at INTEGER NOT NULL
);

CREATE TABLE runtime_sessions (
    id TEXT PRIMARY KEY,
    instance_id TEXT NOT NULL REFERENCES instances(id),
    started_at INTEGER NOT NULL,
    ended_at INTEGER,
    observed_state TEXT NOT NULL,
    owner_generation TEXT NOT NULL
);

CREATE TABLE tasks (
    position INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT NOT NULL UNIQUE,
    kind TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('pending', 'running', 'paused', 'cancel_requested', 'succeeded', 'failed', 'cancelled', 'interrupted')),
    attempt INTEGER NOT NULL CHECK (attempt >= 1),
    retry_of TEXT REFERENCES tasks(id),
    resource TEXT NOT NULL,
    actor TEXT NOT NULL,
    spec TEXT NOT NULL CHECK (json_valid(spec)),
    completed INTEGER NOT NULL CHECK (completed >= 0),
    total INTEGER NOT NULL CHECK (total > 0 AND completed <= total),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    result TEXT CHECK (result IS NULL OR json_valid(result)),
    error TEXT CHECK (error IS NULL OR json_valid(error))
);

CREATE INDEX tasks_state_position ON tasks(state, position);
CREATE TABLE task_locks (
    resource TEXT PRIMARY KEY,
    task_id TEXT NOT NULL UNIQUE REFERENCES tasks(id)
);

CREATE TABLE events (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    timestamp INTEGER NOT NULL,
    event_type TEXT NOT NULL,
    instance_id TEXT REFERENCES instances(id),
    task_id TEXT REFERENCES tasks(id),
    data TEXT NOT NULL CHECK (json_valid(data))
);

CREATE TABLE statistics (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    timestamp INTEGER NOT NULL,
    instance_id TEXT REFERENCES instances(id),
    metric TEXT NOT NULL,
    value REAL NOT NULL
);

CREATE TABLE audit (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    timestamp INTEGER NOT NULL,
    actor TEXT NOT NULL,
    action TEXT NOT NULL,
    resource TEXT,
    outcome TEXT NOT NULL,
    event_seq INTEGER REFERENCES events(seq)
);

CREATE TABLE idempotency (
    actor TEXT NOT NULL,
    scope TEXT NOT NULL,
    key TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    response TEXT NOT NULL CHECK (json_valid(response)),
    created_at INTEGER NOT NULL,
    PRIMARY KEY (actor, scope, key)
);
