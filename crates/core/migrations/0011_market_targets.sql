INSERT INTO market_sources(id,kind,location,branch) VALUES ('installed','personal','','');
CREATE TABLE market_targets (
    id TEXT PRIMARY KEY,
    coordinate TEXT NOT NULL,
    proof TEXT NOT NULL,
    resolved INTEGER NOT NULL,
    body TEXT NOT NULL
);
CREATE TABLE market_installations (
    instance_id TEXT NOT NULL REFERENCES instances(id),
    id TEXT NOT NULL,
    coordinate TEXT NOT NULL,
    entry TEXT,
    script TEXT,
    receipt TEXT NOT NULL,
    installed INTEGER NOT NULL,
    PRIMARY KEY(instance_id, id)
);
CREATE INDEX market_installed_by_identity ON market_installations(id, instance_id);
CREATE TABLE market_aliases (
    alias TEXT PRIMARY KEY,
    canonical_id TEXT NOT NULL,
    domain TEXT NOT NULL
);
CREATE INDEX market_canonical_alias ON market_aliases(canonical_id, alias);
