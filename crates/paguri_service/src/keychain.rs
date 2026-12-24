//! Secrets in the keychain of the system. Every call blocks, and may ask the person to unlock it.

use std::sync::Arc;

use keyring::v1::{Entry, Error as Failure};
use secrecy::{ExposeSecret, SecretString};
use tokio::sync::{Mutex, OwnedMutexGuard};

use crate::Error;

/// How much an entry takes: Windows Credential Manager has a limit
/// (`CRED_MAX_CREDENTIAL_BLOB_SIZE`).
const PART: usize = if cfg!(windows) { 2560 } else { 64 * 1024 };
/// The first part begins with the number of parts.
const DIGITS: usize = 2;

pub trait Keychain: Send + Sync {
    fn read(&self, name: &str) -> Result<Option<SecretString>, Error>;
    fn write(&self, name: &str, value: &SecretString) -> Result<(), Error>;
    /// Fine if there is nothing.
    fn delete(&self, name: &str) -> Result<(), Error>;
}

/// Held until the keychain has written, also when the one who asked has given up: a sign-out that
/// comes after must find what it has to remove.
pub(crate) type Turn = Arc<OwnedMutexGuard<()>>;

/// The keychain for those who may not wait on their own thread. Clones share it.
#[derive(Clone)]
pub(crate) struct Vault {
    keychain: Arc<dyn Keychain>,
    turn: Arc<Mutex<()>>,
}

impl Vault {
    pub(crate) fn new(keychain: impl Keychain + 'static) -> Self {
        Self {
            keychain: Arc::new(keychain),
            turn: Arc::default(),
        }
    }

    pub(crate) async fn turn(&self) -> Turn {
        Arc::new(self.turn.clone().lock_owned().await)
    }

    /// On a thread that may wait. `turn` is held until it is done: `()` if nobody has to wait.
    pub(crate) async fn with<T: Send + 'static>(
        &self,
        turn: impl Send + 'static,
        work: impl FnOnce(&dyn Keychain) -> Result<T, Error> + Send + 'static,
    ) -> Result<T, Error> {
        let keychain = self.keychain.clone();
        let done = tokio::task::spawn_blocking(move || {
            let _turn = turn;
            work(&*keychain)
        });
        done.await.unwrap_or(Err(Error::KeychainUnavailable))
    }
}

/// macOS Keychain, Windows Credential Manager or the Secret Service.
pub struct SystemKeychain {
    service: String,
}

impl SystemKeychain {
    /// Entries of another service are not seen.
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    fn part(&self, name: &str, index: usize) -> Result<Entry, Error> {
        Entry::new(&self.service, &format!("{name}.{index}")).map_err(unavailable)
    }

    fn read_part(&self, name: &str, index: usize) -> Result<Option<Vec<u8>>, Error> {
        match self.part(name, index)?.get_secret() {
            Ok(part) => Ok(Some(part)),
            Err(Failure::NoEntry) => Ok(None),
            Err(error) => Err(unavailable(error)),
        }
    }

    fn delete_parts(&self, name: &str, from: usize, to: usize) -> Result<(), Error> {
        // The first goes last: it knows how many there are.
        for index in (from..to).rev() {
            match self.part(name, index)?.delete_credential() {
                Ok(()) | Err(Failure::NoEntry) => {}
                Err(error) => return Err(unavailable(error)),
            }
        }
        Ok(())
    }

    fn count(&self, name: &str) -> Result<usize, Error> {
        let first = self.read_part(name, 0)?;
        Ok(first.map_or(0, |first| count(&first).unwrap_or(1)))
    }
}

impl Keychain for SystemKeychain {
    fn read(&self, name: &str) -> Result<Option<SecretString>, Error> {
        join(|index| self.read_part(name, index))
    }

    fn write(&self, name: &str, value: &SecretString) -> Result<(), Error> {
        let before = self.count(name)?;
        let parts = split(value.expose_secret(), PART);
        for (index, part) in parts.iter().enumerate().rev() {
            let entry = self.part(name, index)?;
            entry.set_secret(part).map_err(unavailable)?;
        }
        self.delete_parts(name, parts.len(), before)
    }

    fn delete(&self, name: &str) -> Result<(), Error> {
        self.delete_parts(name, 0, self.count(name)?)
    }
}

/// The error of the library can hold what was read, so it goes no further.
fn unavailable(_: Failure) -> Error {
    Error::KeychainUnavailable
}

fn split(value: &str, size: usize) -> Vec<Vec<u8>> {
    let count = (DIGITS + value.len()).div_ceil(size);
    let whole = format!("{count:0DIGITS$}{value}").into_bytes();
    whole.chunks(size).map(<[u8]>::to_vec).collect()
}

fn count(first: &[u8]) -> Option<usize> {
    let digits = std::str::from_utf8(first.get(..DIGITS)?).ok()?;
    digits.parse().ok()
}

/// None if there is nothing, or not something `split` made.
fn join(
    read: impl Fn(usize) -> Result<Option<Vec<u8>>, Error>,
) -> Result<Option<SecretString>, Error> {
    let Some(mut whole) = read(0)? else {
        return Ok(None);
    };
    let Some(count) = count(&whole) else {
        return Ok(None);
    };
    for index in 1..count {
        let Some(part) = read(index)? else {
            return Ok(None);
        };
        whole.extend(part);
    }
    let value = std::str::from_utf8(&whole[DIGITS..]).ok();
    Ok(value.map(SecretString::from))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn joined(parts: &[Vec<u8>]) -> Option<String> {
        let value = join(|index| Ok(parts.get(index).cloned())).unwrap();
        value.map(|v| v.expose_secret().to_owned())
    }

    #[test]
    fn a_long_value_is_kept_in_parts() {
        for length in [0, 1, 7, 8, 9, 100, 700] {
            let value: String = ('a'..='z').cycle().take(length).collect();
            let parts = split(&value, 10);
            assert!(parts.iter().all(|p| p.len() <= 10));
            assert_eq!(count(&parts[0]), Some(parts.len()));
            assert_eq!(joined(&parts), Some(value));
        }
    }

    #[test]
    fn what_is_not_whole_is_nothing() {
        let parts = split("a value that needs parts", 10);
        assert_eq!(joined(&parts[..2]), None);
        assert_eq!(joined(&[]), None);
        assert_eq!(joined(&[b"x".to_vec()]), None);
        assert_eq!(joined(&[b"other".to_vec()]), None);
        assert_eq!(joined(&[b"01\xff".to_vec()]), None);
    }
}
