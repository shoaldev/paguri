//! Integrations: where a person signs in to get the roles of a company.

use serde::{Deserialize, Serialize};

use crate::session::check_region;
use crate::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct IntegrationId(pub(crate) u64);

impl IntegrationId {
    pub fn number(self) -> u64 {
        self.0
    }
}

/// AWS Single Sign-On. Whether the person is signed in is known by the keychain, not saved here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Integration {
    pub(crate) id: IntegrationId,
    pub alias: String,
    pub start_url: String,
    /// Where Single Sign-On is set up, not where the person works.
    pub region: String,
}

impl Integration {
    pub fn id(&self) -> IntegrationId {
        self.id
    }

    pub(crate) fn check(&self) -> Result<()> {
        if self.alias.trim().is_empty() {
            return Err(Error::WrongInput("An integration needs an alias"));
        }
        if clean_start_url(&self.start_url)? != self.start_url {
            return Err(WRONG_URL);
        }
        check_region(&self.region)
    }
}

const WRONG_URL: Error = Error::WrongInput(
    "A portal URL begins with https://, such as https://example.awsapps.com/start",
);

/// The browser shows the portal as `…/start/#/`; AWS wants `…/start`.
pub fn clean_start_url(url: &str) -> Result<String> {
    let url = url.trim();
    let url = url.split_once('#').map_or(url, |(before, _)| before);
    let url = url.trim_end_matches('/');
    let host = url.strip_prefix("https://").ok_or(WRONG_URL)?;
    let strange = |c: char| c.is_whitespace() || c.is_control();
    if host.is_empty() || host.starts_with('/') || host.contains(strange) {
        return Err(WRONG_URL);
    }
    Ok(url.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_url_is_taken_from_the_address_bar() {
        for url in [
            "https://example.awsapps.com/start",
            " https://example.awsapps.com/start/ ",
            "https://example.awsapps.com/start/#/",
            "https://example.awsapps.com/start#/?tab=accounts",
        ] {
            let clean = clean_start_url(url).unwrap();
            assert_eq!(clean, "https://example.awsapps.com/start", "{url}");
        }
    }

    #[test]
    fn other_urls_are_refused() {
        for url in [
            "",
            "https://",
            "https:///start",
            "http://example.awsapps.com/start",
            "example.awsapps.com/start",
            "https://example.awsapps.com/a b",
            "file:///etc/passwd",
        ] {
            assert!(clean_start_url(url).is_err(), "{url}");
        }
    }
}
