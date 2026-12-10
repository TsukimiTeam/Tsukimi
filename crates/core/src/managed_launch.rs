use hmac::{Hmac, Mac};
use serde::Deserialize;
use sha2::Sha256;
use tsukimi_runtime::ManagedLaunchStorage;

use crate::{CoreError, Result, now};

pub(crate) struct ManagedLaunch {
    pub(crate) storage: ManagedLaunchStorage,
    instance: String,
    session: String,
    started_at: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Notice {
    instance_id: String,
    session_id: String,
    value: String,
    timestamp: i64,
    proof: String,
}

impl ManagedLaunch {
    pub(crate) fn new(storage: ManagedLaunchStorage, instance: String, session: String) -> Self {
        Self {
            storage,
            instance,
            session,
            started_at: now(),
        }
    }

    pub(crate) fn notice(&self, intent: bool) -> Result<Option<String>> {
        let Some(bytes) = self.storage.notice(intent)? else {
            return Ok(None);
        };
        verify_notice(
            &bytes,
            &self.instance,
            &self.session,
            self.storage.token(),
            self.started_at,
            intent,
        )
    }
}

fn verify_notice(
    bytes: &[u8],
    instance: &str,
    session: &str,
    token: &str,
    started_at: i64,
    intent: bool,
) -> Result<Option<String>> {
    let notice: Notice = serde_json::from_slice(bytes).map_err(|_| invalid())?;
    if notice.instance_id != instance
        || notice.session_id != session
        || notice.timestamp < started_at
        || notice.timestamp > now() + 1000
        || (intent && now().saturating_sub(notice.timestamp) > 10000)
        || !if intent {
            ["restart", "shutdown"].contains(&notice.value.as_str())
        } else {
            [
                "initializing",
                "awaiting_account",
                "initialized",
                "initialized_without_account",
            ]
            .contains(&notice.value.as_str())
        }
    {
        return Err(invalid());
    }
    let payload = serde_json::to_vec(&(instance, session, &notice.value, notice.timestamp))?;
    let mut signature = Hmac::<Sha256>::new_from_slice(token.as_bytes()).map_err(|_| invalid())?;
    signature.update(&payload);
    let proof = (0..notice.proof.len())
        .step_by(2)
        .map(|offset| {
            notice
                .proof
                .get(offset..offset + 2)
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
        })
        .collect::<Option<Vec<_>>>()
        .filter(|bytes| bytes.len() == 32)
        .ok_or_else(invalid)?;
    signature.verify_slice(&proof).map_err(|_| invalid())?;
    Ok(Some(notice.value))
}

fn invalid() -> CoreError {
    CoreError::new(
        "FRAMEWORK_NOTICE_INVALID",
        "The managed framework notice did not match this authenticated launch session",
        422,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn notices_reject_wrong_session_forgery_expiration_and_unknown_actions() {
        let timestamp = now();
        let token = "token";
        let mut signature = Hmac::<Sha256>::new_from_slice(token.as_bytes()).unwrap();
        signature
            .update(&serde_json::to_vec(&("instance", "session", "restart", timestamp)).unwrap());
        let mut notice = json!({"instanceId":"instance","sessionId":"session","value":"restart","timestamp":timestamp,"proof":crate::hex(&signature.finalize().into_bytes())});
        let check = |value: &serde_json::Value, session| {
            verify_notice(
                &serde_json::to_vec(value).unwrap(),
                "instance",
                session,
                token,
                timestamp - 100,
                true,
            )
        };
        assert_eq!(check(&notice, "session").unwrap(), Some("restart".into()));
        assert!(check(&notice, "other").is_err());
        notice["proof"] = json!("00".repeat(32));
        assert!(check(&notice, "session").is_err());
        notice["value"] = json!("exec");
        assert!(check(&notice, "session").is_err());
        notice["value"] = json!("restart");
        notice["timestamp"] = json!(timestamp - 20000);
        assert!(check(&notice, "session").is_err());
    }
}
