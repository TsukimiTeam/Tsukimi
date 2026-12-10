use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use tokio::sync::{Mutex, OwnedSemaphorePermit, Semaphore};
use tsukimi_local::LocalOwner;

use crate::{
    Fault, epoch,
    remote::{Account, Remote},
};

pub(crate) const TTL: u64 = 3600;
const SETUP_TTL: Duration = Duration::from_secs(900);

fn bytes<const SIZE: usize>() -> Result<[u8; SIZE], Fault> {
    let mut buf = [0; SIZE];
    getrandom::fill(&mut buf).map_err(|_| Fault::internal())?;
    Ok(buf)
}

pub(crate) fn random_hex<const SIZE: usize>() -> Result<String, Fault> {
    Ok(hex::encode(bytes::<SIZE>()?))
}

pub(crate) fn digest(value: &str) -> [u8; 32] {
    Sha256::digest(value.as_bytes()).into()
}

pub(crate) fn denied() -> Fault {
    Fault::new(
        401,
        "unauthenticated",
        "Authentication is required or the credential has expired.",
    )
}
fn busy() -> Fault {
    Fault::new(
        429,
        "auth_limit",
        "Authentication limit reached; try again later.",
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Setup {
    token: String,
    password: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Login {
    username: Option<String>,
    password: String,
    #[serde(default)]
    read_only: bool,
}

#[derive(Clone)]
pub(crate) struct Session {
    pub role: &'static str,
    pub expires: u64,
    pub account: Option<Account>,
    csrf: Arc<str>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SessionView<'a> {
    csrf_token: &'a str,
    expires_at: u64,
    role: &'static str,
}

impl Session {
    pub fn subject(&self) -> &str {
        self.account
            .as_ref()
            .map(|account| account.subject.as_str())
            .unwrap_or("owner-admin")
    }

    pub fn view(&self) -> SessionView<'_> {
        SessionView {
            csrf_token: &self.csrf,
            expires_at: self.expires,
            role: self.role,
        }
    }
}

pub(crate) struct Issued {
    pub token: String,
    pub session: Session,
}

struct Inner {
    phc: Option<String>,
    bootstrap: Option<([u8; 32], Instant)>,
    sessions: HashMap<[u8; 32], Session>,
    window: Instant,
    attempts: u32,
}

pub(crate) struct Auth {
    owner: Arc<LocalOwner>,
    inner: Mutex<Inner>,
    hash_slots: Arc<Semaphore>,
    remote: Option<Arc<Remote>>,
    dummy: Option<String>,
}

impl Auth {
    pub async fn open(
        owner: Arc<LocalOwner>,
        remote: Option<Arc<Remote>>,
    ) -> anyhow::Result<(Self, Option<crate::setup_console::SetupCode>)> {
        let phc = owner.admin_password_hash()?;
        let mut setup_code = None;
        let bootstrap = if let Some(encoded) = &phc {
            let parsed = PasswordHash::new(encoded)
                .map_err(|_| anyhow::anyhow!("invalid administrator credential file"))?;
            anyhow::ensure!(
                parsed.algorithm.as_str() == "argon2id",
                "unsupported password hash"
            );
            owner.clear_bootstrap()?;
            None
        } else {
            let token =
                hex::encode(bytes::<32>().map_err(|_| anyhow::anyhow!("OS random unavailable"))?);
            owner.write_bootstrap(&token)?;
            let verifier = (digest(&token), Instant::now() + SETUP_TTL);
            setup_code = Some(crate::setup_console::SetupCode::new(token));
            Some(verifier)
        };
        let dummy = if remote.is_some() {
            Some(
                hash_password(
                    random_hex::<32>().map_err(|_| anyhow::anyhow!("OS random unavailable"))?,
                )
                .await
                .map_err(|_| anyhow::anyhow!("cannot initialize login verifier"))?,
            )
        } else {
            None
        };
        Ok((
            Self {
                owner,
                inner: Mutex::new(Inner {
                    phc,
                    bootstrap,
                    sessions: HashMap::new(),
                    window: Instant::now(),
                    attempts: 0,
                }),
                hash_slots: Arc::new(Semaphore::new(2)),
                remote,
                dummy,
            },
            setup_code,
        ))
    }

    async fn attempt(&self) -> Result<(), Fault> {
        let mut state = self.inner.lock().await;
        if state.window.elapsed() >= Duration::from_secs(60) {
            state.window = Instant::now();
            state.attempts = 0;
        }
        if state.attempts >= 20 {
            return Err(busy());
        }
        state.attempts += 1;
        Ok(())
    }

    pub async fn setup(&self, form: Setup) -> Result<Issued, Fault> {
        self.attempt().await?;
        let permit = self
            .hash_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| busy())?;
        let mut state = self.inner.lock().await;
        if state.phc.is_some() {
            return Err(Fault::new(
                409,
                "already_initialized",
                "An administrator already exists.",
            ));
        }
        let (expected, expires) = state.bootstrap.as_ref().ok_or_else(denied)?;
        if Instant::now() >= *expires || !bool::from(expected.ct_eq(&digest(&form.token))) {
            return Err(denied());
        }
        let encoded = hash_with_permit(form.password, Some(permit)).await?;
        self.owner
            .install_admin_password_hash(&encoded)
            .map_err(|_| Fault::internal())?;
        state.phc = Some(encoded);
        state.bootstrap = None;
        self.owner
            .clear_bootstrap()
            .map_err(|_| Fault::internal())?;
        Self::issue(&mut state, "admin", None, None)
    }

    pub async fn login(&self, form: Login, previous: Option<&str>) -> Result<Issued, Fault> {
        self.attempt().await?;
        if form.password.len() > 256 {
            return Err(denied());
        }
        let permit = self
            .hash_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| busy())?;
        let (account, candidate, role) = match form.username.as_deref() {
            None | Some("admin") => (None, self.inner.lock().await.phc.clone(), "admin"),
            Some(username) => match self
                .remote
                .as_ref()
                .ok_or_else(denied)?
                .credential(username)
                .await?
            {
                Some((account, encoded)) if account.enabled => {
                    let role = account.role.as_str();
                    (Some(account), Some(encoded), role)
                }
                _ => (None, None, "viewer"),
            },
        };
        let recognized = candidate.is_some();
        let encoded = candidate
            .or_else(|| self.dummy.clone())
            .ok_or_else(denied)?;
        let matches = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            PasswordHash::new(&encoded).is_ok_and(|hash| {
                Argon2::default()
                    .verify_password(form.password.as_bytes(), &hash)
                    .is_ok()
            })
        })
        .await
        .map_err(|_| Fault::internal())?;
        if !matches || !recognized {
            return Err(denied());
        }
        let mut state = self.inner.lock().await;
        Self::issue(
            &mut state,
            if form.read_only { "viewer" } else { role },
            account,
            previous,
        )
    }

    fn issue(
        state: &mut Inner,
        role: &'static str,
        account: Option<Account>,
        previous: Option<&str>,
    ) -> Result<Issued, Fault> {
        let now = epoch();
        state.sessions.retain(|_, session| session.expires > now);
        let previous = previous.map(digest);
        if state.sessions.len() >= 128
            && !previous
                .as_ref()
                .is_some_and(|key| state.sessions.contains_key(key))
        {
            return Err(busy());
        }
        let token = hex::encode(bytes::<32>()?);
        let session = Session {
            role,
            expires: now + TTL,
            account,
            csrf: random_hex::<32>()?.into(),
        };
        if let Some(previous) = previous {
            state.sessions.remove(&previous);
        }
        state.sessions.insert(digest(&token), session.clone());
        Ok(Issued { token, session })
    }

    pub async fn authorize(
        &self,
        token: &str,
        csrf: Option<&str>,
        write: bool,
    ) -> Result<Session, Fault> {
        let session =
            Self::check_session(&mut *self.inner.lock().await, token, csrf, write, epoch())?;
        if let Some(remote) = &self.remote
            && !remote.current(&session).await?
        {
            self.revoke(token).await;
            return Err(denied());
        }
        Ok(session)
    }

    pub async fn revoke(&self, token: &str) {
        self.inner.lock().await.sessions.remove(&digest(token));
    }

    pub async fn active(&self) -> usize {
        let now = epoch();
        self.inner
            .lock()
            .await
            .sessions
            .values()
            .filter(|session| session.expires > now)
            .count()
    }

    fn check_session(
        state: &mut Inner,
        token: &str,
        csrf: Option<&str>,
        write: bool,
        now: u64,
    ) -> Result<Session, Fault> {
        state.sessions.retain(|_, value| value.expires > now);
        let session = state.sessions.get(&digest(token)).ok_or_else(denied)?;
        if write
            && !csrf
                .is_some_and(|value| bool::from(session.csrf.as_bytes().ct_eq(value.as_bytes())))
        {
            return Err(Fault::new(
                403,
                "csrf_denied",
                "A valid session CSRF proof is required.",
            ));
        }
        Ok(session.clone())
    }
}

pub(crate) async fn hash_password(secret: String) -> Result<String, Fault> {
    hash_with_permit(secret, None).await
}

async fn hash_with_permit(
    secret: String,
    permit: Option<OwnedSemaphorePermit>,
) -> Result<String, Fault> {
    if secret.chars().count() < 12 || secret.len() > 256 {
        return Err(Fault::new(
            422,
            "password_length",
            "Use at least 12 characters and at most 256 UTF-8 bytes.",
        ));
    }
    let salt = SaltString::encode_b64(&bytes::<16>()?).map_err(|_| Fault::internal())?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        Argon2::default()
            .hash_password(secret.as_bytes(), &salt)
            .map(|phc| phc.to_string())
    })
    .await
    .map_err(|_| Fault::internal())?
    .map_err(|_| Fault::internal())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn displayed_code(code: crate::setup_console::SetupCode, root: &std::path::Path) -> String {
        let mut screen = Vec::new();
        code.write(&mut screen, true, "http://127.0.0.1:17321", root)
            .unwrap();
        let screen = String::from_utf8(screen).unwrap();
        let token = screen
            .lines()
            .find_map(|line| line.strip_prefix("一次性代码 / One-time setup code: "))
            .expect("terminal must show the setup code")
            .to_owned();
        assert!(token.len() == 64 && token.bytes().all(|c| c.is_ascii_hexdigit()));
        assert!(screen.matches(&token).count() == 1);
        assert!(screen.contains("15 minutes") && screen.contains("http://127.0.0.1:17321"));
        assert!(std::fs::read_to_string(root.join("bootstrap.secret")).unwrap() == token);
        token
    }

    #[tokio::test]
    async fn console_code_tracks_real_verifier_rotation_expiry_and_consumption() {
        let temporary = tempfile::tempdir().unwrap();
        let owner = Arc::new(LocalOwner::acquire(&temporary.path().join("private")).unwrap());
        let form = |token: String| Setup {
            token,
            password: "isolated-password-for-setup-test".into(),
        };
        let (first, code) = Auth::open(owner.clone(), None).await.unwrap();
        let old = displayed_code(code.unwrap(), owner.root());
        drop(first);
        let (second, code) = Auth::open(owner.clone(), None).await.unwrap();
        let current = displayed_code(code.unwrap(), owner.root());
        assert!(old != current);
        assert!(matches!(
            second.setup(form(old)).await,
            Err(Fault(401, _, _))
        ));
        second.inner.lock().await.bootstrap.as_mut().unwrap().1 = Instant::now();
        assert!(matches!(
            second.setup(form(current)).await,
            Err(Fault(401, _, _))
        ));
        drop(second);
        let (third, code) = Auth::open(owner.clone(), None).await.unwrap();
        let usable = displayed_code(code.unwrap(), owner.root());
        assert!(third.setup(form(usable.clone())).await.is_ok());
        assert!(!owner.root().join("bootstrap.secret").exists());
        assert!(matches!(
            third.setup(form(usable)).await,
            Err(Fault(409, _, _))
        ));
        drop(third);
        let (_, code) = Auth::open(owner, None).await.unwrap();
        assert!(
            code.is_none(),
            "initialized users must not get another setup code"
        );
    }

    #[test]
    fn issuing_a_replacement_only_revokes_the_previous_session() {
        let mut state = Inner {
            phc: None,
            bootstrap: None,
            sessions: HashMap::new(),
            window: Instant::now(),
            attempts: 0,
        };
        let previous = Auth::issue(&mut state, "admin", None, None).unwrap();
        let other = Auth::issue(&mut state, "admin", None, None).unwrap();
        let replacement = Auth::issue(&mut state, "viewer", None, Some(&previous.token)).unwrap();
        assert!(!state.sessions.contains_key(&digest(&previous.token)));
        assert!(state.sessions.contains_key(&digest(&other.token)));
        assert_eq!(state.sessions[&digest(&replacement.token)].role, "viewer");
    }

    #[test]
    fn expiry_revokes_reads_and_writes_at_the_deadline() {
        let mut state = Inner {
            phc: None,
            bootstrap: None,
            sessions: HashMap::new(),
            window: Instant::now(),
            attempts: 0,
        };
        let session = Auth::issue(&mut state, "viewer", None, None).unwrap();
        let expires = session.session.expires;
        assert!(Auth::check_session(&mut state, &session.token, None, false, expires - 1).is_ok());
        assert!(Auth::check_session(&mut state, &session.token, None, true, expires - 1).is_err());
        assert!(
            Auth::check_session(
                &mut state,
                &session.token,
                Some(&session.session.csrf),
                true,
                expires - 1
            )
            .is_ok()
        );
        assert!(Auth::check_session(&mut state, &session.token, None, false, expires).is_err());
        assert!(state.sessions.is_empty());
    }
}
