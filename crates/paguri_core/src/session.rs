//! Sessions: which keys to get, and under which name to hand them out.

use serde::{Deserialize, Serialize};

use crate::integration::IntegrationId;
use crate::profile::ProfileName;
use crate::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SessionId(pub(crate) u64);

impl SessionId {
    pub fn number(self) -> u64 {
        self.0
    }
}

/// How the keys are obtained. 007 adds what the last two need.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SessionKind {
    SingleSignOn {
        integration: IntegrationId,
        account_id: String,
        role: String,
    },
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

    /// None for a session that was made by hand.
    pub fn integration(&self) -> Option<IntegrationId> {
        match self.kind {
            SessionKind::SingleSignOn { integration, .. } => Some(integration),
            SessionKind::IamRoleChained | SessionKind::IamUser => None,
        }
    }

    pub(crate) fn check(&self) -> Result<()> {
        if self.alias.trim().is_empty() {
            return Err(Error::WrongInput("A session needs an alias"));
        }
        if let SessionKind::SingleSignOn {
            account_id, role, ..
        } = &self.kind
        {
            if account_id.len() != 12 || !account_id.chars().all(|c| c.is_ascii_digit()) {
                return Err(Error::WrongInput("An account number has 12 digits"));
            }
            if role.trim().is_empty() || role.contains(char::is_control) {
                return Err(Error::WrongInput("A session needs a role"));
            }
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
            kind: SessionKind::IamUser,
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
    fn single_sign_on_needs_an_account_and_a_role() {
        let with = |account_id: &str, role: &str| {
            let mut session = session("Example Corp", "eu-west-1");
            session.kind = SessionKind::SingleSignOn {
                integration: IntegrationId(1),
                account_id: account_id.into(),
                role: role.into(),
            };
            session.check().is_ok()
        };
        assert!(with("111122223333", "ReadOnlyAccess"));
        assert!(!with("1111", "ReadOnlyAccess"));
        assert!(!with("11112222333x", "ReadOnlyAccess"));
        assert!(!with("111122223333", " "));
        assert!(!with("111122223333", "a\nb"));
    }

    #[test]
    fn is_inactive_at_first() {
        assert_eq!(State::default(), State::Inactive);
    }
}
