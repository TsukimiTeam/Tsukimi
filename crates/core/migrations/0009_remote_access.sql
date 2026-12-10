CREATE TABLE remote_host (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    id TEXT NOT NULL CHECK(length(id)=32)
);

INSERT INTO remote_host(singleton,id) VALUES (1,lower(hex(randomblob(16))));

CREATE TABLE remote_accounts (
    username TEXT PRIMARY KEY,
    subject TEXT NOT NULL UNIQUE CHECK(length(subject)=32),
    verifier TEXT NOT NULL,
    role TEXT NOT NULL CHECK(role IN ('admin','operator','viewer')),
    enabled INTEGER NOT NULL CHECK(enabled IN (0,1)),
    grants TEXT NOT NULL CHECK(json_valid(grants)),
    revision INTEGER NOT NULL CHECK(revision>=1)
);

CREATE TABLE remote_account_keys (
    fingerprint TEXT PRIMARY KEY CHECK(length(fingerprint)=64)
);

CREATE TABLE remote_audit (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    timestamp INTEGER NOT NULL,
    host_id TEXT NOT NULL,
    subject TEXT NOT NULL,
    instance_id TEXT,
    action TEXT NOT NULL,
    outcome TEXT NOT NULL,
    request_id TEXT NOT NULL
);
