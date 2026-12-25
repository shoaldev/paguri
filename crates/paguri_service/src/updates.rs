//! Tells once that there is a newer Paguri (011, research R6). Nothing is downloaded.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use paguri_aws::Client;
use semver::Version;

use crate::Event;
use crate::integrations::{Answer, Task};
use crate::sessions::Runner;

const BETWEEN: Duration = Duration::from_secs(24 * 3600);
const AFTER_A_FAILURE: Duration = Duration::from_secs(3600);

/// Who is asked, and for which version.
#[derive(Clone)]
pub struct Updates {
    pub running: Version,
    pub client: Arc<Client>,
}

impl Updates {
    pub fn new(running: &str, client: Client) -> Option<Self> {
        Some(Self {
            running: Version::parse(running).ok()?,
            client: Arc::new(client),
        })
    }
}

/// The page where a person gets it.
pub fn release_page(version: &Version) -> String {
    format!("https://github.com/shoaldev/paguri/releases/tag/v{version}")
}

#[derive(Default)]
pub(crate) struct Look {
    /// None: now.
    next: Option<SystemTime>,
    asking: Option<Task>,
    pub(crate) newer: Option<Version>,
}

/// Whoever has a finished version is told of finished ones only.
fn newest(running: &Version, tags: &[String]) -> Option<Version> {
    let versions = tags
        .iter()
        .filter_map(|t| t.strip_prefix('v')?.parse().ok());
    let for_them = |v: &Version| v.pre.is_empty() || !running.pre.is_empty();
    versions.filter(|v| for_them(v) && v > running).max()
}

impl Runner {
    pub(crate) fn look_for_a_version(&mut self) {
        let Some(updates) = &self.config.updates else {
            return;
        };
        let now = (self.config.now)();
        // Also after somebody set the clock back.
        let waits = |next| now < next && next <= now + BETWEEN;
        if !self.store.workspace().looks_for_versions()
            || self.look.asking.is_some()
            || self.look.next.is_some_and(waits)
        {
            return;
        }
        let client = updates.client.clone();
        let task = self.spawn(async move { Answer::Releases(client.releases().await.ok()) });
        self.look.asking = Some(task);
    }

    /// None: it failed, which is not worth a word.
    pub(crate) fn releases_came(&mut self, tags: Option<Vec<String>>) {
        let Some(updates) = &self.config.updates else {
            return;
        };
        // Turned off meanwhile.
        if self.look.asking.take().is_none() {
            return;
        }
        let wait = if tags.is_some() {
            BETWEEN
        } else {
            AFTER_A_FAILURE
        };
        self.look.next = Some((self.config.now)() + wait);
        let Some(tags) = tags else {
            return;
        };
        self.look.newer = newest(&updates.running, &tags);
        let Some(newer) = self.look.newer.clone() else {
            return;
        };
        if self.store.workspace().told_version() == Some(newer.to_string().as_str()) {
            return;
        }
        // Not kept: it is said again after the next start, which is better than an error now.
        let _ = self.store.change(|w| {
            w.set_told_version(newer.to_string());
            Ok(())
        });
        self.send(Event::NewVersion(newer));
    }

    pub(crate) fn set_look_for_versions(&mut self, look: bool) {
        self.change(|w| {
            w.set_look_for_versions(look);
            Ok(())
        });
        self.look = Look::default();
        self.look_for_a_version();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_that_a_person_wants() {
        let tags = |tags: &[&str]| tags.iter().map(ToString::to_string).collect::<Vec<_>>();
        let all = tags(&[
            "v0.1.0-alpha.10",
            "v0.1.0-alpha.9",
            "v0.1.0",
            "0.9.0",
            "v0.2.0-beta.1",
            "x",
        ]);
        for (running, tags, expected) in [
            ("0.1.0-alpha.9", &all[..2], Some("0.1.0-alpha.10")),
            ("0.1.0-alpha.10", &all[..2], None),
            ("0.1.0-alpha.9", &all, Some("0.2.0-beta.1")),
            ("0.0.9", &all, Some("0.1.0")),
            ("0.1.0", &all, None),
            ("0.3.0", &all, None),
        ] {
            let found = newest(&running.parse().unwrap(), tags);
            assert_eq!(
                found.map(|v| v.to_string()).as_deref(),
                expected,
                "{running}"
            );
        }
    }
}
