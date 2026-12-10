CREATE TABLE migration_host (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    id TEXT NOT NULL UNIQUE
);

CREATE TABLE instance_migration_exports (
    instance_id TEXT PRIMARY KEY REFERENCES instances(id),
    migration_id TEXT NOT NULL UNIQUE,
    target_host TEXT NOT NULL,
    manifest_sha256 TEXT NOT NULL,
    handoff_code TEXT NOT NULL
);

CREATE TABLE instance_migration_imports (
    migration_id TEXT PRIMARY KEY,
    source_host TEXT NOT NULL,
    source_instance TEXT NOT NULL,
    instance_id TEXT NOT NULL UNIQUE REFERENCES instances(id),
    manifest_sha256 TEXT NOT NULL,
    redis_version TEXT,
    active INTEGER NOT NULL DEFAULT 0 CHECK (active IN (0, 1)),
    UNIQUE (source_host, source_instance)
);
