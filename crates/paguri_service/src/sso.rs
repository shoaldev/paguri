//! Sign-ins with AWS Single Sign-On: kept in the keychain, extended, ended, and used to get keys
//! (003, contracts/sso.md).

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use paguri_aws::{Client, Code, Error as AwsError, SignIn};
use paguri_core::integration::{AccountRole, Integration};
use paguri_core::keys::Keys;
use paguri_core::session::SessionKind;
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, OwnedMutexGuard};

use crate::keychain::Keychain;
use crate::{Error, Source};

/// Extended when it is used this long before its end, and the person is told if it cannot be.
pub(crate) const BEFORE_THE_END: Duration = Duration::from_secs(15 * 60);
/// Not the name of an entry: only to learn whether there is a keychain.
const NO_ENTRY: &str = "integration";

/// Held until the keychain has written, also when the one who asked has given up: a sign-out that
/// comes after must find what it has to remove.
type Turn = Arc<OwnedMutexGuard<()>>;

/// What may be known about a sign-in outside of `Sso`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Login {
    pub ends_at: SystemTime,
    /// AWS may extend it: it has not refused yet.
    pub extends: bool,
}

impl Login {
    fn of(sign_in: &SignIn) -> Self {
        Self {
            ends_at: sign_in.ends_at,
            extends: sign_in.refresh_token.is_some(),
        }
    }
}

/// Clones share the keychain. Dropping a future of it cancels.
#[derive(Clone)]
pub struct Sso {
    keychain: Arc<dyn Keychain>,
    connect: Arc<dyn Fn(&str) -> Client + Send + Sync>,
    /// A refresh token may work only once, so one at a time.
    turn: Arc<Mutex<()>>,
    now: Arc<dyn Fn() -> SystemTime + Send + Sync>,
}

/// As it is in the keychain.
#[derive(Serialize)]
struct Written<'a> {
    start_url: &'a str,
    client_id: &'a str,
    client_secret: &'a str,
    access_token: &'a str,
    refresh_token: Option<&'a str>,
    ends_at: u64,
}

#[derive(Deserialize)]
struct Kept {
    start_url: String,
    client_id: String,
    client_secret: SecretString,
    access_token: SecretString,
    refresh_token: Option<SecretString>,
    ends_at: u64,
}

impl Sso {
    /// `connect` is `Client::new`, which takes a region; tests pass a stand-in.
    pub fn new(
        keychain: impl Keychain + 'static,
        connect: impl Fn(&str) -> Client + Send + Sync + 'static,
    ) -> Self {
        Self {
            keychain: Arc::new(keychain),
            connect: Arc::new(connect),
            turn: Arc::default(),
            now: Arc::new(SystemTime::now),
        }
    }

    /// Instead of the clock of the system, as in `Config`.
    pub fn with_clock(mut self, now: impl Fn() -> SystemTime + Send + Sync + 'static) -> Self {
        self.now = Arc::new(now);
        self
    }

    /// Hands over the code and the address to open, and waits for the person. Nothing is kept yet.
    pub async fn sign_in(
        &self,
        start_url: &str,
        region: &str,
        show: impl FnOnce(Code),
    ) -> Result<SignIn, Error> {
        // Before the person does something in the browser that could not be kept.
        self.with_keychain(|k| k.read(NO_ENTRY)).await?;
        Ok((self.connect)(region).sign_in(start_url, show).await?)
    }

    /// In place of an older one.
    pub async fn keep(&self, integration: &Integration, sign_in: &SignIn) -> Result<Login, Error> {
        let turn = self.turn().await;
        self.write(integration, sign_in, &turn).await?;
        Ok(Login::of(sign_in))
    }

    /// What the keychain has. It may have ended.
    pub async fn login(&self, integration: &Integration) -> Result<Option<Login>, Error> {
        let kept = self.read(integration).await?;
        Ok(kept.as_ref().map(Login::of))
    }

    /// Extends the sign-in if it ends soon. One that still ends soon was refused, or, when it
    /// `extends`, AWS could not be asked.
    pub async fn extend(&self, integration: &Integration) -> Result<Login, Error> {
        Ok(Login::of(&self.signed_in(integration).await?))
    }

    /// Every account and role of the person, sorted.
    pub async fn roles(&self, integration: &Integration) -> Result<Vec<AccountRole>, Error> {
        let sign_in = self.signed_in(integration).await?;
        let client = (self.connect)(&integration.region);
        Ok(client.roles(&sign_in.access_token).await?)
    }

    pub async fn keys(
        &self,
        integration: &Integration,
        account_id: &str,
        role: &str,
    ) -> Result<Keys, Error> {
        let sign_in = self.signed_in(integration).await?;
        let client = (self.connect)(&integration.region);
        let keys = client.keys(&sign_in.access_token, account_id, role);
        Ok(keys.await?)
    }

    /// Removes the sign-in from the keychain also when AWS could not be told, and then says why.
    pub async fn sign_out(&self, integration: &Integration) -> Result<(), Error> {
        let turn = self.turn().await;
        // AWS ends a sign-in only for a token that is still valid.
        let told = match self.valid(integration, &turn).await {
            Ok(sign_in) => {
                let client = (self.connect)(&integration.region);
                let told = client.sign_out(&sign_in.access_token).await;
                told.map_err(Error::from)
            }
            Err(Error::Aws(AwsError::NotSignedIn)) => Ok(()),
            Err(error) => Err(error),
        };
        let name = name(integration);
        self.with_keychain(move |k| k.delete(&name)).await?;
        told
    }

    /// Gets the keys of the sessions.
    pub fn source(&self) -> Source {
        let sso = self.clone();
        Arc::new(move |workspace, session| {
            let SessionKind::SingleSignOn {
                integration,
                account_id,
                role,
            } = session.kind
            else {
                let error = AwsError::WrongInput("Paguri cannot start this kind of session yet");
                return Box::pin(async { Err(error.into()) });
            };
            let integration = workspace.integration(integration).cloned();
            let sso = sso.clone();
            Box::pin(async move {
                let integration = integration.ok_or(AwsError::NotSignedIn)?;
                sso.keys(&integration, &account_id, &role).await
            })
        })
    }

    async fn signed_in(&self, integration: &Integration) -> Result<SignIn, Error> {
        let turn = self.turn().await;
        self.valid(integration, &turn).await
    }

    async fn turn(&self) -> Turn {
        Arc::new(self.turn.clone().lock_owned().await)
    }

    async fn valid(&self, integration: &Integration, turn: &Turn) -> Result<SignIn, Error> {
        let kept = self.read(integration).await?;
        let mut sign_in = kept.ok_or(AwsError::NotSignedIn)?;
        let now = (self.now)();
        if sign_in.ends_at > now + BEFORE_THE_END {
            return Ok(sign_in);
        }
        match (self.connect)(&integration.region).extend(&sign_in).await {
            Ok(extended) => {
                self.write(integration, &extended, turn).await?;
                Ok(extended)
            }
            // Not asked again.
            Err(AwsError::NotSignedIn) if sign_in.refresh_token.take().is_some() => {
                self.write(integration, &sign_in, turn).await?;
                if sign_in.ends_at > now {
                    Ok(sign_in)
                } else {
                    Err(AwsError::NotSignedIn.into())
                }
            }
            Err(_) if sign_in.ends_at > now => Ok(sign_in),
            Err(error) => Err(error.into()),
        }
    }

    async fn read(&self, integration: &Integration) -> Result<Option<SignIn>, Error> {
        let name = name(integration);
        let value = self.with_keychain(move |k| k.read(&name)).await?;
        let kept = value.and_then(|v| serde_json::from_str::<Kept>(v.expose_secret()).ok());
        // A new workspace gives the same numbers again: a token must not go to another portal.
        let kept = kept.filter(|k| k.start_url == integration.start_url);
        Ok(kept.map(|kept| SignIn {
            client_id: kept.client_id,
            client_secret: kept.client_secret,
            access_token: kept.access_token,
            refresh_token: kept.refresh_token,
            ends_at: UNIX_EPOCH + Duration::from_secs(kept.ends_at),
        }))
    }

    async fn write(
        &self,
        integration: &Integration,
        sign_in: &SignIn,
        turn: &Turn,
    ) -> Result<(), Error> {
        let ends_at = sign_in.ends_at.duration_since(UNIX_EPOCH);
        let refresh_token = sign_in.refresh_token.as_ref();
        let value = serde_json::to_string(&Written {
            start_url: &integration.start_url,
            client_id: &sign_in.client_id,
            client_secret: sign_in.client_secret.expose_secret(),
            access_token: sign_in.access_token.expose_secret(),
            refresh_token: refresh_token.map(|t| t.expose_secret()),
            ends_at: ends_at.unwrap_or_default().as_secs(),
        });
        let value = SecretString::from(value.map_err(|_| Error::KeychainUnavailable)?);
        let name = name(integration);
        let turn = turn.clone();
        self.with_keychain(move |k| {
            let _turn = turn;
            k.write(&name, &value)
        })
        .await
    }

    /// On a thread that may wait.
    async fn with_keychain<T: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn Keychain) -> Result<T, Error> + Send + 'static,
    ) -> Result<T, Error> {
        let keychain = self.keychain.clone();
        let done = tokio::task::spawn_blocking(move || work(&*keychain)).await;
        done.unwrap_or(Err(Error::KeychainUnavailable))
    }
}

fn name(integration: &Integration) -> String {
    format!("integration-{}", integration.id().number())
}
