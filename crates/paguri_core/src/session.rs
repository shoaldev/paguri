//! Sessions: which keys to get, and under which name to hand them out.

use serde::{Deserialize, Serialize};

use crate::profile::ProfileName;
use crate::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SessionId(pub(crate) u64);

/// How the keys are obtained. 003 and 007 add what each kind needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SessionKind {
    SingleSignOn,
    IamRoleChained,
    IamUser,
}

/// Not saved: every session is inactive when the app starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum State {
    #[default]
    Inactive,
    Pending,
    Active,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    pub(crate) id: SessionId,
    pub alias: String,
    pub kind: SessionKind,
    pub profile: ProfileName,
    pub region: String,
    pub pinned: bool,
}

impl Session {
    pub fn id(&self) -> SessionId {
        self.id
    }

    pub(crate) fn check(&self) -> Result<()> {
        if self.alias.trim().is_empty() {
            return Err(Error::WrongInput("A session needs an alias"));
        }
        check_region(&self.region)
    }
}

/// The region is written to the credentials file, so it must not be able to add a line.
pub(crate) fn check_region(region: &str) -> Result<()> {
    let allowed = |c: char| c.is_ascii_alphanumeric() || c == '-';
    if region.is_empty() || !region.chars().all(allowed) {
        return Err(Error::WrongInput(
            "A region has letters, digits and -, such as eu-west-1",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(alias: &str, region: &str) -> Session {
        Session {
            id: SessionId(1),
            alias: alias.into(),
            kind: SessionKind::SingleSignOn,
            profile: ProfileName::default(),
            region: region.into(),
            pinned: false,
        }
    }

    #[test]
    fn needs_an_alias_and_a_region() {
        assert!(session("Example Corp", "eu-west-1").check().is_ok());
        assert!(session(" ", "eu-west-1").check().is_err());
        assert!(session("Example Corp", "").check().is_err());
        assert!(session("Example Corp", "eu\n[x]").check().is_err());
    }

    #[test]
    fn is_inactive_at_first() {
        assert_eq!(State::default(), State::Inactive);
    }
}
