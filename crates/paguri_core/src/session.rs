//! Sessions: which keys to get, and under which name to hand them out.

use serde::{Deserialize, Serialize};

use crate::address::AddressId;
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
    Federated {
        address: AddressId,
        role_arn: String,
        provider_arn: String,
    },
    IamRoleChained,
    IamUser,
}

/// A role that a login on the page of a company allows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginRole {
    pub role_arn: String,
    pub provider_arn: String,
}

/// What the person fills in for IAM Role Federated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Federated {
    pub alias: String,
    pub profile: ProfileName,
    pub region: String,
    /// The SAML 2.0 Url.
    pub url: String,
    pub role_arn: String,
    pub provider_arn: String,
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
            _ => None,
        }
    }

    /// Where the person logs in for it. None for one that is not federated.
    pub fn address(&self) -> Option<AddressId> {
        match self.kind {
            SessionKind::Federated { address, .. } => Some(address),
            _ => None,
        }
    }

    pub(crate) fn check(&self) -> Result<()> {
        check_alias(&self.alias)?;
        if let SessionKind::Federated {
            role_arn,
            provider_arn,
            ..
        } = &self.kind
        {
            check_role(role_arn)?;
            check_provider(provider_arn)?;
            if account_of(role_arn) != account_of(provider_arn) {
                return Err(Error::WrongInput(
                    "The role and the identity provider must be in the same account",
                ));
            }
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

pub fn check_alias(alias: &str) -> Result<()> {
    if alias.trim().is_empty() {
        return Err(Error::WrongInput("A session needs an alias"));
    }
    Ok(())
}

pub fn check_role(arn: &str) -> Result<()> {
    if name_in(arn, "role").is_none() {
        return Err(Error::WrongInput("Role ARN is not valid"));
    }
    Ok(())
}

pub fn check_provider(arn: &str) -> Result<()> {
    if name_in(arn, "saml-provider").is_none() {
        return Err(Error::WrongInput("Identity Provider is not valid"));
    }
    Ok(())
}

/// The number of the account in an ARN of IAM.
pub fn account_of(arn: &str) -> Option<&str> {
    let account = arn.strip_prefix("arn:aws:iam::")?.get(..12)?;
    account
        .chars()
        .all(|c| c.is_ascii_digit())
        .then_some(account)
}

/// Without its path.
pub fn role_name(arn: &str) -> &str {
    arn.rsplit('/').next().unwrap_or_default()
}

/// What follows the kind in `arn:aws:iam::111122223333:<kind>/<name>`.
fn name_in<'a>(arn: &'a str, kind: &str) -> Option<&'a str> {
    let account = account_of(arn)?;
    let (_, rest) = arn.split_once(account)?;
    let name = rest.strip_prefix(':')?.strip_prefix(kind)?;
    let name = name.strip_prefix('/')?;
    let whole = !name.is_empty() && !name.ends_with('/');
    (whole && name.chars().all(|c| c.is_ascii_graphic())).then_some(name)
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
    fn a_role_and_its_provider_are_in_one_account() {
        let check = |role: &str, provider: &str| {
            let mut session = session("Example Corp", "eu-west-1");
            session.kind = SessionKind::Federated {
                address: AddressId(1),
                role_arn: role.into(),
                provider_arn: provider.into(),
            };
            session.check().is_ok()
        };
        let role = "arn:aws:iam::111122223333:role/Developer";
        let provider = "arn:aws:iam::111122223333:saml-provider/Example";
        assert!(check(role, provider));
        assert!(check(
            "arn:aws:iam::111122223333:role/a/b/Developer",
            provider
        ));
        for wrong in [
            "",
            "Developer",
            "arn:aws:iam::11112222333:role/Developer",
            "arn:aws:iam::1111222233334:role/Developer",
            "arn:aws:iam::11112222333x:role/Developer",
            "arn:aws:iam::111122223333:role/",
            "arn:aws:iam::111122223333:role/a/",
            "arn:aws:iam::111122223333:role/a b",
            "arn:aws:iam::111122223333:roles/Developer",
            "arn:aws:iam::111122223333:user/Developer",
            "arn:aws-cn:iam::111122223333:role/Developer",
            "arn:aws-us-gov:iam::111122223333:role/Developer",
            "arn:aws:iam::11112222333é:role/Developer",
            provider,
        ] {
            assert!(!check(wrong, provider), "{wrong}");
        }
        assert!(!check(role, role));
        assert!(!check(
            role,
            "arn:aws:iam::444455556666:saml-provider/Example"
        ));
    }

    #[test]
    fn a_role_is_shown_without_its_path() {
        assert_eq!(
            role_name("arn:aws:iam::111122223333:role/a/Developer"),
            "Developer"
        );
        assert_eq!(
            account_of("arn:aws:iam::111122223333:role/x"),
            Some("111122223333")
        );
        assert_eq!(account_of("arn:aws:iam::1111"), None);
    }

    #[test]
    fn is_inactive_at_first() {
        assert_eq!(State::default(), State::Inactive);
    }
}
