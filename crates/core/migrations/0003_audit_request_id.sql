ALTER TABLE audit ADD COLUMN request_id TEXT;
ALTER TABLE tasks ADD COLUMN origin_request_id TEXT;
CREATE INDEX audit_request_id ON audit(request_id, id);
