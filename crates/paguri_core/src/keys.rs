//! Temporary keys, and when to get new ones.

use std::fmt;
use std::time::{Duration, SystemTime};

use secrecy::{ExposeSecret, SecretString};

use crate::{Error, Result};

const BEFORE_THE_END: Duration = Duration::from_secs(10 * 60);
const BETWEEN_KEYS: Duration = Duration::from_secs(60);
const FIRST_PAUSE: Duration = Duration::from_secs(5);
const LONGEST_PAUSE: Duration = Duration::from_secs(5 * 60);

/// Keys of a session. In memory and in the credentials file, nowhere else.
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
}

impl fmt::Debug for Keys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Keys")
            .field("ends_at", &self.ends_at)
            .finish_non_exhaustive()
    }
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
}
