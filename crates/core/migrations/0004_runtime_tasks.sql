ALTER TABLE tasks ADD COLUMN progress TEXT CHECK (progress IS NULL OR json_valid(progress));

CREATE TABLE runtime_inventory (
    position INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT NOT NULL UNIQUE,
    manifest_id TEXT,
    provider TEXT NOT NULL,
    version TEXT NOT NULL,
    target TEXT NOT NULL,
    location TEXT NOT NULL UNIQUE,
    ownership TEXT NOT NULL CHECK (ownership IN ('managed', 'system', 'custom')),
    health TEXT CHECK (health IS NULL OR json_valid(health)),
    installed TEXT CHECK (installed IS NULL OR json_valid(installed)),
    created_at INTEGER NOT NULL
);

CREATE TABLE runtime_bindings (
    scope TEXT NOT NULL,
    provider TEXT NOT NULL,
    runtime_id TEXT NOT NULL REFERENCES runtime_inventory(id),
    PRIMARY KEY (scope, provider)
);

CREATE INDEX runtime_bindings_runtime ON runtime_bindings(runtime_id);

CREATE TABLE network_settings (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    value TEXT NOT NULL CHECK (json_valid(value))
);

CREATE TABLE runtime_trust (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    catalog_sequence INTEGER NOT NULL CHECK (catalog_sequence >= 0)
);
