use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    CoreError, Engine, Result,
    instance_types::validate_relative,
    instances::{blocking, detail, input, open_registered},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LevelDbInspect {
    path: String,
}

impl Engine {
    pub(crate) async fn inspect_leveldb(&self, id: &str, body: Value) -> Result<Value> {
        let request: LevelDbInspect = input(body)?;
        validate_relative(&request.path)?;
        if !request.path.starts_with("data/") || !request.path.ends_with("-leveldb") {
            return Err(CoreError::invalid(
                "Select an existing project data directory ending in -leveldb",
            ));
        }
        let mut connection = self.pool().acquire().await?;
        let row = detail(&mut connection, id).await?;
        drop(connection);
        blocking(move || {
            let root = open_registered(&row)?;
            let db = root.subdirectory(&request.path)?;
            let pointer = db.read_bytes("CURRENT", 64).map_err(|_| not_identified())?;
            if !pointer
                .strip_prefix(b"MANIFEST-")
                .and_then(|digits| digits.strip_suffix(b"\n"))
                .is_some_and(|digits| digits.len() >= 6 && digits.iter().all(u8::is_ascii_digit))
            {
                return Err(not_identified());
            }
            let (lock_state, evidence) = match db.has_competing_file_lock("LOCK") {
                Ok(true) if cfg!(windows) => ("busy", "windowsSharingConflict"),
                Ok(true) => ("busy", "posixRecordLock"),
                Ok(false) => ("notObserved", "noConflictAtProbeTime"),
                Err(_) => ("unknown", "lockFileUnavailable"),
            };
            Ok(json!({"layout":"leveldbManifestPointer","lockState":lock_state,"lockEvidence":evidence,"access":"inspectionOnly"}))
        }).await
    }
}

fn not_identified() -> CoreError {
    CoreError::new(
        "LEVELDB_LAYOUT_UNVERIFIED",
        "A bounded LevelDB CURRENT manifest pointer could not be verified",
        422,
    )
}
