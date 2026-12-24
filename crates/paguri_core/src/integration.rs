//! Integrations: where a person signs in to get the roles of a company.

use serde::{Deserialize, Serialize};

use crate::profile::ProfileName;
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
    /// What the person set for the sessions that a logout removed, for the next sync.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) remembered: Vec<Remembered>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Remembered {
    pub(crate) account_id: String,
    pub(crate) role: String,
    pub(crate) profile: ProfileName,
    pub(crate) region: String,
    pub(crate) pinned: bool,
}

/// A role that the person may use in an account.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct AccountRole {
    pub account_name: String,
    pub account_id: String,
    pub role: String,
}

/// Where Single Sign-On can be set up (005, research R12).
pub const REGIONS: [&str; 34] = [
    "af-south-1",
    "ap-east-1",
    "ap-east-2",
    "ap-northeast-1",
    "ap-northeast-2",
    "ap-northeast-3",
    "ap-south-1",
    "ap-south-2",
    "ap-southeast-1",
    "ap-southeast-2",
    "ap-southeast-3",
    "ap-southeast-4",
    "ap-southeast-5",
    "ap-southeast-6",
    "ap-southeast-7",
    "ca-central-1",
    "ca-west-1",
    "eu-central-1",
    "eu-central-2",
    "eu-north-1",
    "eu-south-1",
    "eu-south-2",
    "eu-west-1",
    "eu-west-2",
    "eu-west-3",
    "il-central-1",
    "me-central-1",
    "me-south-1",
    "mx-central-1",
    "sa-east-1",
    "us-east-1",
    "us-east-2",
    "us-west-1",
    "us-west-2",
];

impl Integration {
    pub fn id(&self) -> IntegrationId {
        self.id
    }

    pub(crate) fn check(&self) -> Result<()> {
        check_alias(&self.alias)?;
        if clean_start_url(&self.start_url)? != self.start_url {
            return Err(WRONG_URL);
        }
        check_region(&self.region)?;
        let mut remembered = self.remembered.iter();
        remembered.try_for_each(|r| check_region(&r.region))
    }
}

pub fn check_alias(alias: &str) -> Result<()> {
    if alias.trim().is_empty() {
        return Err(Error::WrongInput("An integration needs an alias"));
    }
    Ok(())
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
    fn regions_are_sorted_and_can_be_used() {
        assert!(REGIONS.is_sorted_by(|a, b| a < b));
        assert!(REGIONS.iter().all(|r| check_region(r).is_ok()));
    }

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
