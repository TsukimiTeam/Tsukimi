CREATE TABLE market_sources (
    id TEXT PRIMARY KEY, kind TEXT NOT NULL, location TEXT NOT NULL, branch TEXT NOT NULL,
    channel TEXT NOT NULL DEFAULT 'auto', enabled INTEGER NOT NULL DEFAULT 1,
    ttl INTEGER NOT NULL DEFAULT 21600, attempted INTEGER, succeeded INTEGER, error TEXT
);
INSERT INTO market_sources(id,kind,location,branch) VALUES
    ('community','guoba','https://github.com/yhArcadia/Yunzai-Bot-plugins-index','main'),
    ('personal','personal','','');
CREATE TABLE market_documents (
    source TEXT NOT NULL REFERENCES market_sources(id) ON DELETE CASCADE,file TEXT NOT NULL,
    revision TEXT NOT NULL, validators TEXT NOT NULL,digest TEXT NOT NULL,content BLOB NOT NULL,
    synced INTEGER NOT NULL,diagnostics TEXT NOT NULL,previous BLOB, PRIMARY KEY(source,file)
);
CREATE TABLE market_rows (
    source TEXT NOT NULL REFERENCES market_sources(id) ON DELETE CASCADE,file TEXT NOT NULL,
    id TEXT NOT NULL,category TEXT NOT NULL,search TEXT NOT NULL,body TEXT NOT NULL,
    PRIMARY KEY(source,file,id,category)
);
CREATE INDEX market_by_identity ON market_rows(id);
CREATE INDEX market_by_category ON market_rows(category,id);
CREATE TABLE market_preferences (id TEXT PRIMARY KEY,favorite INTEGER NOT NULL, personal_trust INTEGER NOT NULL,note TEXT NOT NULL);
CREATE TABLE market_trust_state (domain TEXT PRIMARY KEY,sequence INTEGER NOT NULL,digest TEXT NOT NULL,manifest BLOB NOT NULL,signature TEXT NOT NULL);
