CREATE TABLE instance_isolation (
    instance_id TEXT PRIMARY KEY REFERENCES instances(id),
    revision INTEGER NOT NULL CHECK(revision >= 0),
    policy TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE market_plugin_snapshots (
    instance_id TEXT NOT NULL REFERENCES instances(id),
    plugin_id TEXT NOT NULL,
    snapshot_id TEXT NOT NULL,
    receipt TEXT NOT NULL,
    PRIMARY KEY(instance_id, plugin_id, snapshot_id)
);
