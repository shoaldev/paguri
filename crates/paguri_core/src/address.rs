//! Login addresses: the pages of companies that log in with SAML (012).

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AddressId(pub(crate) u64);

impl AddressId {
    pub fn number(self) -> u64 {
        self.0
    }
}

/// The SAML 2.0 Url of a session. The login itself is kept by the browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Address {
    pub(crate) id: AddressId,
    pub(crate) url: String,
    /// A login worked and has not been found ended.
    pub(crate) logged_in: bool,
}

impl Address {
    pub fn id(&self) -> AddressId {
        self.id
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn logged_in(&self) -> bool {
        self.logged_in
    }
}

/// As it was pasted, without the spaces around it.
pub fn clean_url(url: &str) -> Result<String> {
    const WRONG: Error = Error::WrongInput("The address must begin with https://");
    let url = url.trim();
    let rest = url.strip_prefix("https://").ok_or(WRONG)?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let strange = |c: char| c.is_whitespace() || c.is_control() || c == '\\';
    if host.is_empty() || host.starts_with(':') || host.contains('@') || url.contains(strange) {
        return Err(Error::WrongInput("This is not the address of a page"));
    }
    Ok(url.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_of_login_pages_are_taken_as_they_are() {
        for url in [
            "https://login.example.com/saml/aws",
            "https://accounts.google.com/o/saml2/initsso?idpid=C0&spid=1&forceauthn=false",
            "https://localhost:8443/realms/example/protocol/saml/clients/aws",
            "https://login.example.com/#/a@b",
        ] {
            assert_eq!(clean_url(&format!(" {url}\n")).unwrap(), url);
        }
    }

    #[test]
    fn others_are_refused() {
        for url in [
            "",
            "https://",
            "https:///saml",
            "https://:443/saml",
            "http://login.example.com/saml",
            "login.example.com",
            "https://person@login.example.com/saml",
            "https://login.example.com/a b",
            "https://login.example.com\\@example.org",
            "file:///etc/passwd",
            "--no-sandbox",
        ] {
            assert!(clean_url(url).is_err(), "{url}");
        }
    }
}
