CREATE TABLE resource_samples (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    instance_id TEXT NOT NULL REFERENCES instances(id),
    session_id TEXT NOT NULL REFERENCES instance_processes(session_id),
    slot INTEGER NOT NULL,
    sampled_at INTEGER NOT NULL,
    payload TEXT NOT NULL CHECK (json_valid(payload)),
    UNIQUE (session_id, slot)
);

CREATE INDEX resource_samples_instance ON resource_samples(instance_id, seq);
CREATE INDEX resource_samples_session ON resource_samples(session_id, seq DESC);
CREATE INDEX resource_samples_retention ON resource_samples(sampled_at);

CREATE TABLE resource_rollups (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    instance_id TEXT NOT NULL REFERENCES instances(id),
    hour INTEGER NOT NULL,
    samples INTEGER NOT NULL,
    complete_samples INTEGER NOT NULL,
    resident_samples INTEGER NOT NULL,
    resident_sum REAL NOT NULL,
    resident_max INTEGER,
    cpu_samples INTEGER NOT NULL,
    cpu_sum REAL NOT NULL,
    cpu_max REAL,
    UNIQUE (instance_id, hour)
);

CREATE INDEX resource_rollups_instance ON resource_rollups(instance_id, seq);
CREATE INDEX resource_rollups_retention ON resource_rollups(hour);
CREATE INDEX instance_event_history ON events(instance_id, seq);

CREATE TABLE schedules (
    position INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT NOT NULL UNIQUE,
    instance_id TEXT NOT NULL REFERENCES instances(id),
    action TEXT NOT NULL CHECK (action IN ('restart', 'sqlite_backup')),
    sqlite_path TEXT,
    recurrence TEXT NOT NULL CHECK (json_valid(recurrence)),
    missed_policy TEXT NOT NULL CHECK (missed_policy IN ('skip', 'run_once')),
    enabled INTEGER NOT NULL CHECK (enabled IN (0, 1)),
    revision INTEGER NOT NULL CHECK (revision >= 1),
    next_run_at INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    CHECK ((enabled = 1 AND next_run_at IS NOT NULL) OR (enabled = 0 AND next_run_at IS NULL)),
    CHECK ((action = 'restart' AND sqlite_path IS NULL) OR (action = 'sqlite_backup' AND sqlite_path IS NOT NULL))
);

CREATE INDEX schedules_instance ON schedules(instance_id, position);
CREATE INDEX schedules_due ON schedules(next_run_at, position) WHERE enabled=1;

CREATE TABLE schedule_runs (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT NOT NULL UNIQUE,
    schedule_id TEXT NOT NULL REFERENCES schedules(id),
    revision INTEGER NOT NULL,
    scheduled_for INTEGER NOT NULL,
    observed_at INTEGER NOT NULL,
    dispatched_at INTEGER,
    missed_occurrences INTEGER NOT NULL CHECK (missed_occurrences >= 0),
    task_id TEXT UNIQUE REFERENCES tasks(id),
    skip_reason TEXT,
    CHECK ((task_id IS NOT NULL AND skip_reason IS NULL) OR (task_id IS NULL AND skip_reason IS NOT NULL)),
    CHECK (dispatched_at IS NULL OR task_id IS NOT NULL),
    UNIQUE (schedule_id, scheduled_for)
);

CREATE INDEX schedule_runs_history ON schedule_runs(schedule_id, seq);
CREATE INDEX schedule_runs_retention ON schedule_runs(observed_at);
