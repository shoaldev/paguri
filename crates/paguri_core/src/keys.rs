//! Temporary keys, and when to get new ones.

use std::fmt;
use std::time::{Duration, SystemTime};

use jiff::Timestamp;
use secrecy::{ExposeSecret, SecretString};

use crate::{Error, Result};

const BEFORE_THE_END: Duration = Duration::from_secs(10 * 60);
const BETWEEN_KEYS: Duration = Duration::from_secs(60);
const FIRST_PAUSE: Duration = Duration::from_secs(5);
const LONGEST_PAUSE: Duration = Duration::from_secs(5 * 60);
/// A try that finds no network costs almost nothing, and the network may be back at any moment.
const LONGEST_PAUSE_OFFLINE: Duration = Duration::from_secs(15);

/// Keys of a session. In memory, and with `credential-file-method` in the credentials file; those that
/// an MFA code gave also in the keychain.
#[derive(Clone)]
pub struct Keys {
    pub(crate) access_key_id: SecretString,
    pub(crate) secret_access_key: SecretString,
    pub(crate) session_token: SecretString,
    ends_at: SystemTime,
}

impl Keys {
    pub fn new(
        access_key_id: SecretString,
        secret_access_key: SecretString,
        session_token: SecretString,
        ends_at: SystemTime,
    ) -> Result<Self> {
        for value in [&access_key_id, &secret_access_key, &session_token] {
            let value = value.expose_secret();
            // A line break would add a line of its own to the credentials file.
            if value.is_empty() || value.chars().any(|c| c.is_control() || c.is_whitespace()) {
                return Err(Error::WrongInput("The keys are not in the form AWS uses"));
            }
        }
        Ok(Self {
            access_key_id,
            secret_access_key,
            session_token,
            ends_at,
        })
    }

    pub fn ends_at(&self) -> SystemTime {
        self.ends_at
    }

    pub fn access_key_id(&self) -> &SecretString {
        &self.access_key_id
    }

    pub fn secret_access_key(&self) -> &SecretString {
        &self.secret_access_key
    }

    pub fn session_token(&self) -> &SecretString {
        &self.session_token
    }

    /// One line of JSON, as AWS tools want it from a `credential_process` (009, contracts/command.md).
    pub fn for_tools(&self) -> SecretString {
        // Whole seconds, and never later than the real end.
        let end = self.ends_at.duration_since(SystemTime::UNIX_EPOCH);
        let end = i64::try_from(end.unwrap_or_default().as_secs()).ok();
        let end = end.and_then(|end| Timestamp::from_second(end).ok());
        let output = serde_json::json!({
            "Version": 1,
            "AccessKeyId": self.access_key_id.expose_secret(),
            "SecretAccessKey": self.secret_access_key.expose_secret(),
            "SessionToken": self.session_token.expose_secret(),
            "Expiration": end.unwrap_or(Timestamp::MAX).to_string(),
        });
        output.to_string().into()
    }
}

impl fmt::Debug for Keys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Keys")
            .field("ends_at", &self.ends_at)
            .finish_non_exhaustive()
    }
}

/// Of an IAM User. They work until somebody deletes them, so they are kept only in the keychain.
#[derive(Clone)]
pub struct AccessKeys {
    id: SecretString,
    secret: SecretString,
}

impl AccessKeys {
    pub fn new(id: &str, secret: &str) -> Result<Self> {
        let (id, secret) = (id.trim(), secret.trim());
        check_key_id(id)?;
        check_secret(secret)?;
        Ok(Self {
            id: id.into(),
            secret: secret.into(),
        })
    }

    pub fn id(&self) -> &SecretString {
        &self.id
    }

    pub fn secret(&self) -> &SecretString {
        &self.secret
    }
}

impl fmt::Debug for AccessKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AccessKeys")
    }
}

pub fn check_key_id(id: &str) -> Result<()> {
    let allowed = |c: char| c.is_ascii_uppercase() || c.is_ascii_digit();
    let is_id = (16..=128).contains(&id.len()) && id.chars().all(allowed);
    if is_id && id.starts_with("ASIA") {
        return Err(Error::WrongInput(
            "This key is a temporary one. Use a key that begins with AKIA",
        ));
    }
    if !is_id || !id.starts_with("AKIA") {
        return Err(Error::WrongInput("Access Key ID is not valid"));
    }
    Ok(())
}

pub fn check_secret(secret: &str) -> Result<()> {
    if secret.is_empty() || secret.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(Error::WrongInput("Secret Access Key is not valid"));
    }
    Ok(())
}

/// Ten minutes before the end, but not within a minute after the keys came: some sources give keys
/// that end soon, and that must not become a loop.
pub fn renew_at(received: SystemTime, ends_at: SystemTime) -> SystemTime {
    let before_the_end = ends_at.checked_sub(BEFORE_THE_END).unwrap_or(received);
    before_the_end.max(received + BETWEEN_KEYS)
}

/// The pause after a number of failures in a row: 5 seconds, doubled each time, 5 minutes at most.
pub fn pause_after(failures: u32) -> Duration {
    let doubled = 2u32.saturating_pow(failures.saturating_sub(1));
    FIRST_PAUSE.saturating_mul(doubled).min(LONGEST_PAUSE)
}

/// The same after a try that found no network: 15 seconds at most.
pub fn pause_offline(failures: u32) -> Duration {
    pause_after(failures).min(LONGEST_PAUSE_OFFLINE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(secret: &str) -> Result<Keys> {
        let end = SystemTime::UNIX_EPOCH + Duration::from_secs(1);
        Keys::new("ASIAEXAMPLE".into(), secret.into(), "token".into(), end)
    }

    #[test]
    fn debug_shows_no_secret() {
        let text = format!("{:?}", keys("hidden-value").unwrap());
        assert!(text.contains("ends_at"));
        for secret in ["ASIAEXAMPLE", "hidden-value", "token"] {
            assert!(!text.contains(secret), "{text}");
        }
    }

    #[test]
    fn a_value_cannot_add_a_line() {
        for value in ["", "a\nb", "a\r", "a\0", "a b"] {
            assert!(keys(value).is_err(), "{value:?}");
        }
    }

    #[test]
    fn tools_get_one_line_of_json() {
        let part = Duration::from_millis(1_798_126_800_999);
        let keys = Keys::new(
            "ASIAEXAMPLE".into(),
            "a/b+c\"d".into(),
            "token".into(),
            SystemTime::UNIX_EPOCH + part,
        );
        let text = keys.unwrap().for_tools();
        assert!(!text.expose_secret().contains('\n'));
        let output: serde_json::Value = serde_json::from_str(text.expose_secret()).unwrap();
        let expected = serde_json::json!({
            "Version": 1,
            "AccessKeyId": "ASIAEXAMPLE",
            "SecretAccessKey": "a/b+c\"d",
            "SessionToken": "token",
            "Expiration": "2026-12-24T15:40:00Z",
        });
        assert_eq!(output, expected);
        assert!(!format!("{text:?}").contains("ASIA"));
    }

    #[test]
    fn access_keys_are_checked_and_not_shown() {
        const ID: &str = "AKIAHIDDENEXAMPLE";
        let keys = AccessKeys::new(&format!(" {ID}\n"), " hidden/value+ ").unwrap();
        assert_eq!(keys.id().expose_secret(), ID);
        assert_eq!(keys.secret().expose_secret(), "hidden/value+");
        assert_eq!(format!("{keys:?}"), "AccessKeys");
        for id in [
            "",
            "AKIA",
            "akiahiddenexample",
            "ABCDHIDDENEXAMPLE",
            "AKIAHIDDEN EXAMPLE",
        ] {
            let error = AccessKeys::new(id, "secret").unwrap_err();
            assert_eq!(error.to_string(), "Access Key ID is not valid");
        }
        let error = AccessKeys::new("ASIAHIDDENEXAMPLE", "secret").unwrap_err();
        assert!(error.to_string().contains("temporary"));
        for secret in ["", " ", "a b", "a\nb"] {
            assert!(AccessKeys::new(ID, secret).is_err());
        }
    }

    #[test]
    fn renews_ten_minutes_before_the_end() {
        let now = SystemTime::now();
        let hour = Duration::from_secs(3600);
        assert_eq!(renew_at(now, now + hour), now + Duration::from_secs(3000));
    }

    #[test]
    fn keys_that_end_soon_do_not_become_a_loop() {
        let now = SystemTime::now();
        let soon = now + Duration::from_secs(120);
        assert_eq!(renew_at(now, soon), now + Duration::from_secs(60));
    }

    #[test]
    fn a_clock_that_jumped_ahead_is_past_the_time_to_renew() {
        let received = SystemTime::now();
        let ends_at = received + Duration::from_secs(3600);
        let after_sleep = received + Duration::from_secs(8 * 3600);
        assert!(after_sleep >= renew_at(received, ends_at));
    }

    #[test]
    fn pauses_grow_up_to_five_minutes() {
        let seconds: Vec<_> = (1..=8).map(|n| pause_after(n).as_secs()).collect();
        assert_eq!(seconds, [5, 10, 20, 40, 80, 160, 300, 300]);
        assert_eq!(pause_after(u32::MAX), LONGEST_PAUSE);
    }

    #[test]
    fn pauses_without_a_network_stay_short() {
        let seconds: Vec<_> = (1..=5).map(|n| pause_offline(n).as_secs()).collect();
        assert_eq!(seconds, [5, 10, 15, 15, 15]);
    }
}
