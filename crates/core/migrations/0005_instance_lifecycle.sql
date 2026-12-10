CREATE TABLE instance_details (
    instance_id TEXT PRIMARY KEY REFERENCES instances(id),
    canonical_key TEXT NOT NULL UNIQUE,
    inspection TEXT NOT NULL CHECK (json_valid(inspection)),
    configuration TEXT NOT NULL CHECK (json_valid(configuration)),
    revision INTEGER NOT NULL DEFAULT 0,
    managed INTEGER NOT NULL DEFAULT 0 CHECK (managed IN (0, 1)),
    forgotten INTEGER NOT NULL DEFAULT 0 CHECK (forgotten IN (0, 1)),
    operation_generation INTEGER NOT NULL DEFAULT 0,
    restart_at INTEGER,
    logs_pruned_through INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL
);

CREATE TABLE instance_processes (
    session_id TEXT PRIMARY KEY,
    instance_id TEXT NOT NULL REFERENCES instances(id),
    generation INTEGER NOT NULL,
    process TEXT CHECK (process IS NULL OR json_valid(process)),
    database_process TEXT CHECK (database_process IS NULL OR json_valid(database_process)),
    database_port INTEGER,
    runtime_ids TEXT NOT NULL CHECK (json_valid(runtime_ids)),
    started_at INTEGER NOT NULL,
    ended_at INTEGER,
    exit_code INTEGER,
    reason TEXT NOT NULL,
    owner_generation TEXT NOT NULL
);

CREATE UNIQUE INDEX instance_active_process ON instance_processes(instance_id) WHERE ended_at IS NULL;

CREATE TABLE runtime_leases (
    instance_id TEXT NOT NULL REFERENCES instances(id),
    session_id TEXT NOT NULL REFERENCES instance_processes(session_id),
    runtime_id TEXT NOT NULL REFERENCES runtime_inventory(id),
    PRIMARY KEY (session_id, runtime_id)
);

CREATE INDEX runtime_leases_runtime ON runtime_leases(runtime_id);
CREATE INDEX instance_process_history ON instance_processes(instance_id, generation DESC);

CREATE TABLE instance_logs (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    instance_id TEXT NOT NULL REFERENCES instances(id),
    session_id TEXT NOT NULL,
    timestamp INTEGER NOT NULL,
    stream TEXT NOT NULL,
    text TEXT NOT NULL,
    bytes INTEGER NOT NULL
);

CREATE INDEX instance_logs_cursor ON instance_logs(instance_id, seq);
CREATE TABLE instance_restart_history (
    instance_id TEXT NOT NULL REFERENCES instances(id),
    timestamp INTEGER NOT NULL
);
CREATE INDEX instance_restart_window ON instance_restart_history(instance_id, timestamp);

CREATE TABLE instance_plans (
    id TEXT PRIMARY KEY,
    actor TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    spec TEXT NOT NULL CHECK (json_valid(spec)),
    review TEXT NOT NULL CHECK (json_valid(review)),
    instance_id TEXT REFERENCES instances(id)
);
