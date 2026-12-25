//! Sessions: which keys to get, and under which name to hand them out.

use serde::{Deserialize, Serialize};

use crate::address::AddressId;
use crate::integration::IntegrationId;
use crate::profile::ProfileName;
use crate::{Error, Result};

/// Of the session of a role.
const LONGEST_NAME: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SessionId(pub(crate) u64);

impl SessionId {
    pub fn number(self) -> u64 {
        self.0
    }
}

/// How the keys are obtained.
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
    IamRoleChained {
        assumer: Assumer,
        role_arn: String,
        /// None: `role_session_name` makes one at each start.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        role_session_name: Option<String>,
    },
    /// Its access keys are in the keychain.
    IamUser {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mfa_device: Option<String>,
    },
}

/// Whose keys assume the role of a chained session.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Assumer {
    /// Not the number of its session: a logout and a sync give it another one (007, research R2).
    Role {
        integration: IntegrationId,
        account_id: String,
        role: String,
    },
    /// Federated or an IAM User.
    Session(SessionId),
}

impl Assumer {
    /// None for a chained session, which cannot be one.
    pub fn of(session: &Session) -> Option<Self> {
        match &session.kind {
            SessionKind::SingleSignOn {
                integration,
                account_id,
                role,
            } => Some(Self::Role {
                integration: *integration,
                account_id: account_id.clone(),
                role: role.clone(),
            }),
            SessionKind::Federated { .. } | SessionKind::IamUser { .. } => {
                Some(Self::Session(session.id))
            }
            SessionKind::IamRoleChained { .. } => None,
        }
    }
}

/// A role that a login on the page of a company allows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginRole {
    pub role_arn: String,
    pub provider_arn: String,
}

/// What the person fills in for a session, without secrets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub alias: String,
    pub profile: ProfileName,
    pub region: String,
    pub access: Access,
}

/// By access method. A text that may be missing is empty then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Access {
    Federated {
        /// The SAML 2.0 Url.
        url: String,
        role_arn: String,
        provider_arn: String,
    },
    Chained {
        assumer: Assumer,
        role_arn: String,
        role_session_name: String,
    },
    User {
        mfa_device: String,
    },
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

    /// None for one that is not chained.
    pub fn assumer(&self) -> Option<&Assumer> {
        match &self.kind {
            SessionKind::IamRoleChained { assumer, .. } => Some(assumer),
            _ => None,
        }
    }

    /// Of its role. None for an IAM User.
    pub fn account_id(&self) -> Option<&str> {
        match &self.kind {
            SessionKind::SingleSignOn { account_id, .. } => Some(account_id),
            _ => account_of(self.role_arn()?),
        }
    }

    /// Not for a role of an integration: only AWS knows the end of its name (010, research R6).
    pub fn role_arn(&self) -> Option<&str> {
        match &self.kind {
            SessionKind::Federated { role_arn, .. }
            | SessionKind::IamRoleChained { role_arn, .. } => Some(role_arn),
            SessionKind::SingleSignOn { .. } | SessionKind::IamUser { .. } => None,
        }
    }

    /// AWS opens its web console only for a role.
    pub fn has_console(&self) -> bool {
        !matches!(self.kind, SessionKind::IamUser { .. })
    }

    /// Whether a role of the integration is its assumer.
    pub fn starts_from(&self, id: IntegrationId) -> bool {
        matches!(self.assumer(), Some(Assumer::Role { integration, .. }) if *integration == id)
    }

    pub(crate) fn check(&self) -> Result<()> {
        check_alias(&self.alias)?;
        match &self.kind {
            SessionKind::Federated {
                role_arn,
                provider_arn,
                ..
            } => {
                check_role(role_arn)?;
                check_provider(provider_arn)?;
                if account_of(role_arn) != account_of(provider_arn) {
                    return Err(Error::WrongInput(
                        "The role and the identity provider must be in the same account",
                    ));
                }
            }
            SessionKind::SingleSignOn {
                account_id, role, ..
            } => check_account_role(account_id, role)?,
            SessionKind::IamRoleChained {
                assumer,
                role_arn,
                role_session_name,
            } => {
                check_role(role_arn)?;
                if let Some(name) = role_session_name {
                    check_session_name(name)?;
                }
                if let Assumer::Role {
                    account_id, role, ..
                } = assumer
                {
                    check_account_role(account_id, role)?;
                }
            }
            SessionKind::IamUser { mfa_device } => {
                if let Some(device) = mfa_device {
                    check_mfa_device(device)?;
                }
            }
        }
        check_region(&self.region)
    }
}

fn check_account_role(account_id: &str, role: &str) -> Result<()> {
    if account_id.len() != 12 || !account_id.chars().all(|c| c.is_ascii_digit()) {
        return Err(Error::WrongInput("An account number has 12 digits"));
    }
    if role.trim().is_empty() || role.contains(char::is_control) {
        return Err(Error::WrongInput("A session needs a role"));
    }
    Ok(())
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

/// What AWS accepts as the name of a session of a role.
fn in_session_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || "_+=,.@-".contains(c)
}

pub fn check_session_name(name: &str) -> Result<()> {
    if !(2..=LONGEST_NAME).contains(&name.len()) || !name.chars().all(in_session_name) {
        return Err(Error::WrongInput(
            "Use 2 to 64 letters, digits and _ + = , . @ -",
        ));
    }
    Ok(())
}

/// For a chained session without a name: says Paguri and the user of the computer.
pub fn role_session_name(user: &str) -> String {
    let user = user.trim().chars().take(LONGEST_NAME);
    let user: String = user
        .map(|c| if in_session_name(c) { c } else { '-' })
        .collect();
    if user.is_empty() {
        return "paguri".into();
    }
    let mut name = format!("paguri-{user}");
    name.truncate(LONGEST_NAME);
    name
}

/// The ARN of a virtual device, or the serial number of one that is held in the hand. Not a
/// security key: it has no code of six digits.
pub fn check_mfa_device(device: &str) -> Result<()> {
    let in_serial = |c: char| c.is_ascii_alphanumeric() || "_+=/:,.@-".contains(c);
    let is_right = if device.starts_with("arn:") {
        name_in(device, "mfa").is_some()
    } else {
        (9..=256).contains(&device.len()) && device.chars().all(in_serial)
    };
    if !is_right {
        return Err(Error::WrongInput("Mfa Device is not valid"));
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
            kind: SessionKind::IamUser { mfa_device: None },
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
    fn says_what_there_is_to_copy() {
        let role = "arn:aws:iam::111122223333:role/team/Developer";
        let account = "111122223333";
        for (kind, account_id, role_arn, has_console) in [
            (
                SessionKind::SingleSignOn {
                    integration: IntegrationId(1),
                    account_id: account.into(),
                    role: "Developer".into(),
                },
                Some(account),
                None,
                true,
            ),
            (
                SessionKind::Federated {
                    address: AddressId(1),
                    role_arn: role.into(),
                    provider_arn: "arn:aws:iam::111122223333:saml-provider/Example".into(),
                },
                Some(account),
                Some(role),
                true,
            ),
            (
                SessionKind::IamRoleChained {
                    assumer: Assumer::Session(SessionId(2)),
                    role_arn: role.into(),
                    role_session_name: None,
                },
                Some(account),
                Some(role),
                true,
            ),
            (SessionKind::IamUser { mfa_device: None }, None, None, false),
        ] {
            let mut session = session("Example Corp", "eu-west-1");
            session.kind = kind;
            assert_eq!(session.account_id(), account_id);
            assert_eq!(session.role_arn(), role_arn);
            assert_eq!(session.has_console(), has_console);
        }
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
    fn a_device_is_an_arn_or_a_serial_number() {
        for right in [
            "arn:aws:iam::111122223333:mfa/ada",
            "arn:aws:iam::111122223333:mfa/team/ada",
            "GAHT12345678",
        ] {
            assert!(check_mfa_device(right).is_ok(), "{right}");
        }
        for wrong in [
            "",
            "GAHT1234",
            "GAHT 12345678",
            "arn:aws:iam::111122223333:mfa/",
            "arn:aws:iam::1111:mfa/ada",
            "arn:aws:iam::111122223333:user/ada",
            "arn:aws:iam::111122223333:u2f/user/ada/key",
            &"1".repeat(257),
        ] {
            assert!(check_mfa_device(wrong).is_err(), "{wrong}");
            let mut session = session("CI", "eu-west-1");
            session.kind = SessionKind::IamUser {
                mfa_device: Some(wrong.into()),
            };
            assert!(session.check().is_err());
        }
    }

    #[test]
    fn a_chained_session_needs_a_role_and_a_right_name() {
        let check = |role_arn: &str, name: Option<&str>, account_id: &str| {
            let mut session = session("Billing", "eu-west-1");
            session.kind = SessionKind::IamRoleChained {
                assumer: Assumer::Role {
                    integration: IntegrationId(1),
                    account_id: account_id.into(),
                    role: "ReadOnlyAccess".into(),
                },
                role_arn: role_arn.into(),
                role_session_name: name.map(Into::into),
            };
            session.check().is_ok()
        };
        let (role, account) = ("arn:aws:iam::444455556666:role/Audit", "111122223333");
        assert!(check(role, None, account));
        assert!(check(role, Some("a_b+c=d,e.f@g-h"), account));
        assert!(!check("Audit", None, account));
        assert!(!check(role, None, "1111"));
        for wrong in ["", "a", "a b", "é-é", "a/b", &"a".repeat(65)] {
            assert!(!check(role, Some(wrong), account), "{wrong}");
        }
    }

    #[test]
    fn a_name_is_made_that_aws_accepts() {
        for (user, expected) in [
            ("ada", "paguri-ada"),
            ("Ada Lovelace", "paguri-Ada-Lovelace"),
            ("Đạt", "paguri---t"),
            ("", "paguri"),
            (" ", "paguri"),
        ] {
            assert_eq!(role_session_name(user), expected);
        }
        let long = role_session_name(&"a".repeat(200));
        assert_eq!(long.len(), 64);
        assert!(check_session_name(&long).is_ok());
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
