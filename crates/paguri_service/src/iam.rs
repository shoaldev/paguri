//! Keys for IAM users and chained sessions (007, contracts/service.md).

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use paguri_aws::{Client, Error as AwsError, MfaCode};
use paguri_core::keys::{AccessKeys, Keys};
use paguri_core::session::{Session, SessionId, SessionKind, role_session_name};
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};

use crate::keychain::{Keychain, Turn, Vault};
use crate::{Error, Source};

/// A session renews ten minutes before the end of its keys: later than this they would ask for a
/// code at once (research R5).
const TOO_SOON: Duration = Duration::from_secs(15 * 60);

/// Clones share the keychain.
#[derive(Clone)]
pub struct Iam {
    vault: Vault,
    connect: Arc<dyn Fn(&str) -> Client + Send + Sync>,
    /// For chained sessions without a name of their own.
    session_name: String,
    now: Arc<dyn Fn() -> SystemTime + Send + Sync>,
}

/// As it is in the keychain. `mfa`: what a code gave.
#[derive(Serialize)]
struct Written<'a> {
    access_key_id: &'a str,
    secret_access_key: &'a str,
    mfa: Option<WrittenMfa<'a>>,
}

#[derive(Serialize)]
struct WrittenMfa<'a> {
    device: &'a str,
    access_key_id: &'a str,
    secret_access_key: &'a str,
    session_token: &'a str,
    ends_at: u64,
}

#[derive(Deserialize)]
struct Kept {
    access_key_id: SecretString,
    secret_access_key: SecretString,
    mfa: Option<KeptMfa>,
}

#[derive(Deserialize)]
struct KeptMfa {
    device: String,
    access_key_id: SecretString,
    secret_access_key: SecretString,
    session_token: SecretString,
    ends_at: u64,
}

impl Kept {
    fn access_keys(&self) -> Result<AccessKeys, Error> {
        let (id, secret) = (&self.access_key_id, &self.secret_access_key);
        AccessKeys::new(id.expose_secret(), secret.expose_secret()).map_err(|_| Error::NoAccessKeys)
    }
}

impl Iam {
    /// `connect` is `Client::new`, which takes a region; tests pass a stand-in. `user` is the name
    /// of the person on this computer.
    pub fn new(
        keychain: impl Keychain + 'static,
        connect: impl Fn(&str) -> Client + Send + Sync + 'static,
        user: &str,
    ) -> Self {
        Self {
            vault: Vault::new(keychain),
            connect: Arc::new(connect),
            session_name: role_session_name(user),
            now: Arc::new(SystemTime::now),
        }
    }

    /// Instead of the clock of the system, as in `Config`.
    pub fn with_clock(mut self, now: impl Fn() -> SystemTime + Send + Sync + 'static) -> Self {
        self.now = Arc::new(now);
        self
    }

    /// Gets the keys of IAM users and chained sessions; `others` those of the rest, also when a
    /// chained session starts from them.
    pub fn source(&self, others: Source) -> Source {
        let iam = self.clone();
        Arc::new(move |workspace, session| {
            let (iam, of_user) = (iam.clone(), iam.clone());
            let of_one = |session: Session| match &session.kind {
                SessionKind::IamUser { .. } => {
                    Box::pin(async move { of_user.keys_of_user(&session).await })
                }
                _ => others(workspace, session),
            };
            if session.assumer().is_none() {
                return of_one(session);
            }
            let keys = workspace.assumer_of(&session).map(of_one);
            Box::pin(async move {
                let keys = keys.ok_or(Error::AssumerRefused)?.await;
                iam.assume(&session, keys).await
            })
        })
    }

    /// The second half of a chain, with what the assumer got.
    pub(crate) async fn assume(
        &self,
        session: &Session,
        keys: Result<Keys, Error>,
    ) -> Result<Keys, Error> {
        let keys = keys.map_err(|error| match error {
            Error::Aws(AwsError::AccessDenied | AwsError::LoginRefused) => Error::AssumerRefused,
            // The choice would change another session.
            Error::OtherRoles(_) => Error::AssumerLacksRole,
            error => error,
        })?;
        let SessionKind::IamRoleChained {
            role_arn,
            role_session_name,
            ..
        } = &session.kind
        else {
            return Ok(keys);
        };
        let name = role_session_name.as_ref().unwrap_or(&self.session_name);
        let client = (self.connect)(&session.region);
        Ok(client.keys_of_role(&keys, role_arn, name).await?)
    }

    /// The address of the web console, for the role that has the keys.
    pub(crate) async fn console(
        &self,
        keys: &Keys,
        region: &str,
        hours: Option<u8>,
    ) -> Result<SecretString, Error> {
        let client = (self.connect)(region);
        Ok(client.console_address(keys, region, hours).await?)
    }

    async fn keys_of_user(&self, session: &Session) -> Result<Keys, Error> {
        let turn = self.vault.turn().await;
        let kept = self.read(session.id(), &turn).await?;
        drop(turn);
        let SessionKind::IamUser {
            mfa_device: Some(device),
        } = &session.kind
        else {
            let client = (self.connect)(&session.region);
            return Ok(client.keys_of_user(&kept.access_keys()?, None).await?);
        };
        let mfa = kept.mfa.filter(|mfa| mfa.device == *device);
        let mfa = mfa.ok_or(Error::CodeNeeded)?;
        let ends_at = UNIX_EPOCH + Duration::from_secs(mfa.ends_at);
        if ends_at <= (self.now)() + TOO_SOON {
            return Err(Error::CodeNeeded);
        }
        let (id, secret) = (mfa.access_key_id, mfa.secret_access_key);
        Keys::new(id, secret, mfa.session_token, ends_at).map_err(|_| Error::CodeNeeded)
    }

    /// Whether the access keys work, without a code: it would be used up (research R8). None: those
    /// that are kept.
    pub(crate) async fn try_keys(
        &self,
        session: &Session,
        typed: Option<AccessKeys>,
    ) -> Result<Keys, Error> {
        let keys = match typed {
            Some(keys) => keys,
            None => {
                let turn = self.vault.turn().await;
                self.read(session.id(), &turn).await?.access_keys()?
            }
        };
        let client = (self.connect)(&session.region);
        Ok(client.keys_of_user(&keys, None).await?)
    }

    /// Keeps what AWS gives for the code.
    pub(crate) async fn confirm(&self, session: &Session, code: SecretString) -> Result<(), Error> {
        let SessionKind::IamUser {
            mfa_device: Some(device),
        } = &session.kind
        else {
            return Ok(());
        };
        // Until it is written, or new access keys could be replaced by the old ones.
        let turn = self.vault.turn().await;
        let access_keys = self.read(session.id(), &turn).await?.access_keys()?;
        let mfa = MfaCode {
            device,
            code: &code,
        };
        let client = (self.connect)(&session.region);
        let keys = client.keys_of_user(&access_keys, Some(mfa)).await?;
        let written = Some((device.as_str(), &keys));
        self.write(session.id(), &access_keys, written, turn).await
    }

    /// In place of older ones, and of what a code gave for them.
    pub(crate) async fn keep(&self, session: SessionId, keys: &AccessKeys) -> Result<(), Error> {
        let turn = self.vault.turn().await;
        self.write(session, keys, None, turn).await
    }

    pub(crate) async fn forget(&self, session: SessionId) -> Result<(), Error> {
        let turn = self.vault.turn().await;
        let name = name(session);
        self.vault.with(turn, move |k| k.delete(&name)).await
    }

    async fn read(&self, session: SessionId, turn: &Turn) -> Result<Kept, Error> {
        let name = name(session);
        let read = self.vault.with(turn.clone(), move |k| k.read(&name));
        let kept = read.await?.ok_or(Error::NoAccessKeys)?;
        serde_json::from_str(kept.expose_secret()).map_err(|_| Error::NoAccessKeys)
    }

    async fn write(
        &self,
        session: SessionId,
        keys: &AccessKeys,
        mfa: Option<(&str, &Keys)>,
        turn: Turn,
    ) -> Result<(), Error> {
        let mfa = mfa.map(|(device, keys)| {
            let ends_at = keys.ends_at().duration_since(UNIX_EPOCH);
            WrittenMfa {
                device,
                access_key_id: keys.access_key_id().expose_secret(),
                secret_access_key: keys.secret_access_key().expose_secret(),
                session_token: keys.session_token().expose_secret(),
                ends_at: ends_at.unwrap_or_default().as_secs(),
            }
        });
        let value = serde_json::to_string(&Written {
            access_key_id: keys.id().expose_secret(),
            secret_access_key: keys.secret().expose_secret(),
            mfa,
        });
        let value = SecretString::from(value.map_err(|_| Error::KeychainUnavailable)?);
        let name = name(session);
        self.vault.with(turn, move |k| k.write(&name, &value)).await
    }
}

pub(crate) fn name(session: SessionId) -> String {
    format!("session-{}", session.number())
}
