CREATE TABLE plugin_protection_settings (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1), automatic INTEGER NOT NULL CHECK(automatic IN (0,1))
);
INSERT INTO plugin_protection_settings VALUES(1,1);
CREATE TABLE plugin_security_rules (
    domain TEXT NOT NULL, advisory_id TEXT NOT NULL, advisory TEXT NOT NULL, plugin TEXT NOT NULL,
    withdrawn INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(domain, advisory_id)
);
CREATE TABLE plugin_security_findings (
    id TEXT PRIMARY KEY, domain TEXT NOT NULL, advisory_id TEXT NOT NULL,
    instance_id TEXT REFERENCES instances(id), path TEXT NOT NULL, version TEXT NOT NULL, target TEXT NOT NULL,
    state TEXT NOT NULL, acknowledged INTEGER NOT NULL DEFAULT 0, requested INTEGER NOT NULL DEFAULT 0,
    ticket TEXT, updated_at INTEGER NOT NULL,
    FOREIGN KEY(domain,advisory_id) REFERENCES plugin_security_rules(domain,advisory_id)
);
CREATE INDEX plugin_findings_instance ON plugin_security_findings(instance_id,state);
CREATE TABLE plugin_security_pending (instance_id TEXT PRIMARY KEY REFERENCES instances(id));
CREATE TABLE plugin_security_identity (
    repository TEXT NOT NULL, pin TEXT NOT NULL, repository_id TEXT NOT NULL, owner_id TEXT NOT NULL,
    PRIMARY KEY(repository,pin)
);
