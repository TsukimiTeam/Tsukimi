CREATE INDEX events_type_seq ON events(event_type, seq);
CREATE INDEX audit_timestamp ON audit(timestamp, id);
CREATE INDEX tasks_resource_state ON tasks(resource, state);
CREATE INDEX runtime_sessions_instance ON runtime_sessions(instance_id, started_at);
