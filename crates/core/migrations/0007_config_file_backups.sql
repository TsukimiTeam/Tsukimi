CREATE TABLE config_file_backups (
    id TEXT PRIMARY KEY,
    instance_id TEXT NOT NULL REFERENCES instances(id),
    relative_path TEXT NOT NULL,
    sha256 TEXT NOT NULL,
    replacement_sha256 TEXT NOT NULL,
    applied INTEGER NOT NULL DEFAULT 0 CHECK (applied IN (0,1)),
    created_at INTEGER NOT NULL
);
CREATE INDEX config_file_backups_path ON config_file_backups(instance_id,relative_path,created_at DESC);

CREATE TABLE guoba_grants (
    instance_id TEXT NOT NULL REFERENCES instances(id),
    plugin_id TEXT COLLATE NOCASE NOT NULL,
    sha256 TEXT NOT NULL,
    allow_secrets INTEGER NOT NULL CHECK (allow_secrets IN (0,1)),
    PRIMARY KEY(instance_id,plugin_id)
);

CREATE TABLE project_plans (
    id TEXT PRIMARY KEY REFERENCES tasks(id),
    instance_id TEXT NOT NULL REFERENCES instances(id),
    kind TEXT NOT NULL,
    manifest TEXT NOT NULL CHECK (json_valid(manifest)),
    expires_at INTEGER NOT NULL
);

CREATE TABLE project_runtime_leases (
    task_id TEXT NOT NULL REFERENCES tasks(id),
    runtime_id TEXT NOT NULL REFERENCES runtime_inventory(id),
    PRIMARY KEY (task_id,runtime_id)
);
CREATE INDEX project_runtime_leases_runtime ON project_runtime_leases(runtime_id);
