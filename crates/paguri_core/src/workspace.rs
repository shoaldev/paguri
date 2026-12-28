//! `workspace.json`: sessions, integrations, profiles, options, and what Paguri wrote to the AWS files. No secrets.

use std::mem::discriminant;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::address::{Address, AddressId, clean_url};
use crate::file::{self, Lock};
use crate::integration::{
    AccountRole, Integration, IntegrationId, Remembered, check_alias, clean_start_url,
};
use crate::list::{Filter, Segment};
use crate::profile::ProfileName;
use crate::session::{Access, Assumer, Draft, Session, SessionId, SessionKind, check_region};
use crate::{Error, Result};

const VERSION: u32 = 1;
const FILE: &str = "workspace.json";
const LOCK: &str = "aws-files.lock";
const DEFAULT_REGION: &str = "us-east-1";

/// Of a web console session; AWS allows no more than the last.
pub const CONSOLE_HOURS: std::ops::RangeInclusive<u8> = 1..=12;

fn one_hour() -> u8 {
    *CONSOLE_HOURS.start()
}

fn is_one_hour(hours: &u8) -> bool {
    *hours == one_hour()
}

/// How tools get the keys. The names are those of Leapp (009).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Method {
    /// Keys in the credentials file.
    #[default]
    #[serde(rename = "credential-file-method")]
    CredentialFile,
    /// An entry in the config file that asks Paguri.
    #[serde(rename = "credential-process-method")]
    CredentialProcess,
}

impl Method {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// An entry that Paguri wrote and has not taken out yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnedEntry {
    /// Behind every link.
    pub(crate) file: PathBuf,
    pub(crate) profile: ProfileName,
    /// SHA-256 of each line, without its ending.
    pub(crate) lines: Vec<String>,
    /// The file did not end with a line break and got one.
    pub(crate) added_newline: bool,
    /// The file was not there.
    pub(crate) created_file: bool,
    /// In the config file, where a section is named `profile name`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) config: bool,
}

fn yes() -> bool {
    true
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde wants a reference")]
fn is_yes(look: &bool) -> bool {
    *look
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    version: u32,
    next_id: u64,
    default_region: String,
    #[serde(default, skip_serializing_if = "Method::is_default")]
    method: Method,
    #[serde(default = "one_hour", skip_serializing_if = "is_one_hour")]
    console_hours: u8,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    segments: Vec<Segment>,
    /// Whether to ask once a day for a newer Paguri, and to install it (014).
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    look_for_versions: bool,
    /// The newest one that the person was told of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    told_version: Option<String>,
    /// The person does not want this one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    skipped_version: Option<String>,
    /// It could not be trusted, or did not start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    failed_version: Option<String>,
    profiles: Vec<ProfileName>,
    integrations: Vec<Integration>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    addresses: Vec<Address>,
    sessions: Vec<Session>,
    pub(crate) owned: Vec<OwnedEntry>,
}

impl Default for Workspace {
    fn default() -> Self {
        Self {
            version: VERSION,
            next_id: 1,
            default_region: DEFAULT_REGION.into(),
            method: Method::default(),
            console_hours: one_hour(),
            segments: Vec::new(),
            look_for_versions: true,
            told_version: None,
            skipped_version: None,
            failed_version: None,
            profiles: vec![ProfileName::default()],
            integrations: Vec::new(),
            addresses: Vec::new(),
            sessions: Vec::new(),
            owned: Vec::new(),
        }
    }
}

impl Workspace {
    pub fn default_region(&self) -> &str {
        &self.default_region
    }

    /// For sessions that are added later.
    pub fn set_default_region(&mut self, region: String) -> Result<()> {
        check_region(&region)?;
        self.default_region = region;
        Ok(())
    }

    pub fn method(&self) -> Method {
        self.method
    }

    pub fn set_method(&mut self, method: Method) {
        self.method = method;
    }

    pub fn console_hours(&self) -> u8 {
        self.console_hours
    }

    pub fn set_console_hours(&mut self, hours: u8) -> Result<()> {
        if !CONSOLE_HOURS.contains(&hours) {
            return Err(Error::WrongInput(
                "A web console session lasts 1 to 12 hours",
            ));
        }
        self.console_hours = hours;
        Ok(())
    }

    pub fn looks_for_versions(&self) -> bool {
        self.look_for_versions
    }

    pub fn set_look_for_versions(&mut self, look: bool) {
        self.look_for_versions = look;
    }

    pub fn told_version(&self) -> Option<&str> {
        self.told_version.as_deref()
    }

    pub fn set_told_version(&mut self, version: String) {
        self.told_version = Some(version);
    }

    pub fn skipped_version(&self) -> Option<&str> {
        self.skipped_version.as_deref()
    }

    pub fn set_skipped_version(&mut self, version: String) {
        self.skipped_version = Some(version);
    }

    pub fn failed_version(&self) -> Option<&str> {
        self.failed_version.as_deref()
    }

    pub fn set_failed_version(&mut self, version: String) {
        self.failed_version = Some(version);
    }

    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    /// In place of the one with this name.
    pub fn save_segment(&mut self, name: &str, filter: Filter) -> Result<()> {
        let segment = Segment {
            name: name.trim().into(),
            filter,
        };
        check_segment(&segment)?;
        match self.segments.iter_mut().find(|s| s.name == segment.name) {
            Some(old) => *old = segment,
            None => self.segments.push(segment),
        }
        Ok(())
    }

    pub fn delete_segment(&mut self, name: &str) {
        self.segments.retain(|s| s.name != name);
    }

    pub fn profiles(&self) -> &[ProfileName] {
        &self.profiles
    }

    pub fn integrations(&self) -> &[Integration] {
        &self.integrations
    }

    pub fn integration(&self, id: IntegrationId) -> Option<&Integration> {
        self.integrations.iter().find(|i| i.id == id)
    }

    pub fn sessions(&self) -> &[Session] {
        &self.sessions
    }

    pub fn session(&self, id: SessionId) -> Option<&Session> {
        self.sessions.iter().find(|s| s.id == id)
    }

    pub fn addresses(&self) -> &[Address] {
        &self.addresses
    }

    pub fn address(&self, id: AddressId) -> Option<&Address> {
        self.addresses.iter().find(|a| a.id == id)
    }

    pub fn add_address(&mut self, url: &str) -> Result<AddressId> {
        let url = self.new_url(url)?;
        Ok(self.push_address(url))
    }

    /// Its sessions follow. The login goes: the page may be that of another company.
    pub fn edit_address(&mut self, id: AddressId, url: &str) -> Result<()> {
        if clean_url(url)? == self.address(id).ok_or(NO_ADDRESS)?.url {
            return Ok(());
        }
        let url = self.new_url(url)?;
        let address = self.address_mut(id)?;
        address.url = url;
        address.logged_in = false;
        Ok(())
    }

    /// Not while sessions use it.
    pub fn delete_address(&mut self, id: AddressId) -> Result<()> {
        self.address_mut(id)?;
        let sessions = self.sessions.iter().filter(|s| s.address() == Some(id));
        let sessions: Vec<_> = sessions.map(|s| s.alias.clone()).collect();
        if !sessions.is_empty() {
            return Err(Error::AddressInUse { sessions });
        }
        self.addresses.retain(|a| a.id != id);
        Ok(())
    }

    pub fn note_login(&mut self, id: AddressId, logged_in: bool) -> Result<()> {
        self.address_mut(id)?.logged_in = logged_in;
        Ok(())
    }

    fn address_mut(&mut self, id: AddressId) -> Result<&mut Address> {
        let found = self.addresses.iter_mut().find(|a| a.id == id);
        found.ok_or(NO_ADDRESS)
    }

    fn new_url(&self, url: &str) -> Result<String> {
        let url = clean_url(url)?;
        if self.addresses.iter().any(|a| a.url == url) {
            return Err(Error::WrongInput("This address is there already"));
        }
        Ok(url)
    }

    fn push_address(&mut self, url: String) -> AddressId {
        let id = AddressId(self.next_id);
        self.next_id += 1;
        self.addresses.push(Address {
            id,
            url,
            logged_in: false,
        });
        id
    }

    /// Adds its address and its profile if they are new.
    pub fn add_draft(&mut self, new: Draft) -> Result<SessionId> {
        let kind = self.kind_of(new.access)?;
        self.bring_profile(&new.profile);
        self.add_session(new.alias.trim().into(), kind, new.profile, new.region)
    }

    /// Keeps the number and the pin. The access method cannot change. The address it had stays.
    pub fn edit_with_draft(&mut self, id: SessionId, new: Draft) -> Result<()> {
        let mut session = self.session(id).ok_or(NO_SESSION)?.clone();
        let kind = self.kind_of(new.access)?;
        if discriminant(&kind) != discriminant(&session.kind) {
            return Err(NO_SESSION);
        }
        self.bring_profile(&new.profile);
        session.alias = new.alias.trim().into();
        (session.kind, session.profile, session.region) = (kind, new.profile, new.region);
        self.change_session(session)
    }

    fn kind_of(&mut self, access: Access) -> Result<SessionKind> {
        let optional = |text: String| Some(text.trim().to_owned()).filter(|t| !t.is_empty());
        Ok(match access {
            Access::Federated {
                url,
                role_arn,
                provider_arn,
            } => {
                let url = clean_url(&url)?;
                let address = self.addresses.iter().find(|a| a.url == url).map(|a| a.id);
                SessionKind::Federated {
                    address: address.unwrap_or_else(|| self.push_address(url)),
                    role_arn: role_arn.trim().into(),
                    provider_arn: provider_arn.trim().into(),
                }
            }
            Access::Chained {
                assumer,
                role_arn,
                role_session_name,
            } => SessionKind::IamRoleChained {
                assumer,
                role_arn: role_arn.trim().into(),
                role_session_name: optional(role_session_name),
            },
            Access::User { mfa_device } => SessionKind::IamUser {
                mfa_device: optional(mfa_device),
            },
        })
    }

    fn bring_profile(&mut self, name: &ProfileName) {
        if !self.profiles.contains(name) {
            self.profiles.push(name.clone());
        }
    }

    /// The session whose keys a chained session needs first. For a role of an integration it is made
    /// here: a logout or a sync may have removed the one in the list. None for other sessions.
    pub fn assumer_of(&self, session: &Session) -> Option<Session> {
        let SessionKind::IamRoleChained { assumer, .. } = &session.kind else {
            return None;
        };
        match assumer.clone() {
            Assumer::Session(id) => self.session(id).cloned(),
            Assumer::Role {
                integration,
                account_id,
                role,
            } => Some(Session {
                kind: SessionKind::SingleSignOn {
                    integration,
                    account_id,
                    role,
                },
                ..session.clone()
            }),
        }
    }

    pub fn add_integration(
        &mut self,
        alias: String,
        start_url: &str,
        region: String,
    ) -> Result<IntegrationId> {
        let integration = Integration {
            id: IntegrationId(self.next_id),
            alias,
            start_url: clean_start_url(start_url)?,
            region,
            remembered: Vec::new(),
        };
        integration.check()?;
        self.next_id += 1;
        let id = integration.id;
        self.integrations.push(integration);
        Ok(id)
    }

    pub fn rename_integration(&mut self, id: IntegrationId, alias: String) -> Result<()> {
        check_alias(&alias)?;
        self.integration_mut(id)?.alias = alias;
        Ok(())
    }

    /// Makes the sessions of the integration those of `roles`, and keeps what the person set (005,
    /// research R4). Gives the sessions that went.
    pub fn sync(&mut self, id: IntegrationId, roles: &[AccountRole]) -> Result<Vec<SessionId>> {
        let remembered = std::mem::take(&mut self.integration_mut(id)?.remembered);
        let mut roles = roles.to_vec();
        roles.sort();
        roles.dedup_by(|a, b| a.account_id == b.account_id && a.role == b.role);

        let find = |session: &Session| roles.iter().find(|r| is_of(session, id, r));
        let gone = self.remove_sessions(|s| s.integration() == Some(id) && find(s).is_none());
        for session in &mut self.sessions {
            if let Some(role) = find(session) {
                session.alias.clone_from(&role.account_name);
                session.check()?;
            }
        }
        for role in &roles {
            if self.sessions.iter().any(|s| is_of(s, id, role)) {
                continue;
            }
            let mut before = remembered.iter();
            let before = before.find(|r| r.account_id == role.account_id && r.role == role.role);
            let kind = SessionKind::SingleSignOn {
                integration: id,
                account_id: role.account_id.clone(),
                role: role.role.clone(),
            };
            let (profile, region) = match before {
                Some(before) => (before.profile.clone(), before.region.clone()),
                None => (ProfileName::default(), self.default_region.clone()),
            };
            self.add_session(role.account_name.clone(), kind, profile, region)?;
            if let Some(added) = self.sessions.last_mut() {
                added.pinned = before.is_some_and(|b| b.pinned);
            }
        }
        Ok(gone)
    }

    /// Removes the sessions of the integration and remembers what the person set. Gives the
    /// sessions that went.
    pub fn forget_sessions(&mut self, id: IntegrationId) -> Result<Vec<SessionId>> {
        let of_integration = self
            .sessions
            .iter()
            .filter_map(|session| match &session.kind {
                SessionKind::SingleSignOn {
                    integration,
                    account_id,
                    role,
                } if *integration == id => Some(Remembered {
                    account_id: account_id.clone(),
                    role: role.clone(),
                    profile: session.profile.clone(),
                    region: session.region.clone(),
                    pinned: session.pinned,
                }),
                _ => None,
            });
        let new: Vec<_> = of_integration.collect();
        // What an earlier logout remembered stays until a sync.
        let remembered = &mut self.integration_mut(id)?.remembered;
        for new in new {
            remembered.retain(|r| r.account_id != new.account_id || r.role != new.role);
            remembered.push(new);
        }
        Ok(self.remove_sessions(|s| s.integration() == Some(id)))
    }

    /// With its sessions and those that start from its roles. Gives them.
    pub fn delete_integration(&mut self, id: IntegrationId) -> Result<Vec<SessionId>> {
        self.integration_mut(id)?;
        self.integrations.retain(|i| i.id != id);
        Ok(self.remove_sessions(|s| s.integration() == Some(id) || s.starts_from(id)))
    }

    fn integration_mut(&mut self, id: IntegrationId) -> Result<&mut Integration> {
        let found = self.integrations.iter_mut().find(|i| i.id == id);
        found.ok_or(NO_INTEGRATION)
    }

    fn remove_sessions(&mut self, goes: impl Fn(&Session) -> bool) -> Vec<SessionId> {
        let gone = self.sessions.iter().filter(|s| goes(s));
        let gone: Vec<_> = gone.map(Session::id).collect();
        self.sessions.retain(|s| !gone.contains(&s.id));
        gone
    }

    pub fn add_session(
        &mut self,
        alias: String,
        kind: SessionKind,
        profile: ProfileName,
        region: String,
    ) -> Result<SessionId> {
        let session = Session {
            id: SessionId(self.next_id),
            alias,
            kind,
            profile,
            region,
            pinned: false,
        };
        self.check_session(&session)?;
        self.next_id += 1;
        let id = session.id;
        self.sessions.push(session);
        Ok(id)
    }

    /// Replaces the session with the same id.
    pub fn change_session(&mut self, session: Session) -> Result<()> {
        self.check_session(&session)?;
        let old = self.sessions.iter_mut().find(|s| s.id == session.id);
        *old.ok_or(NO_SESSION)? = session;
        Ok(())
    }

    /// Adds the profile if there is none with this name.
    pub fn use_profile(&mut self, id: SessionId, name: ProfileName) -> Result<()> {
        let session = self.sessions.iter_mut().find(|s| s.id == id);
        session.ok_or(NO_SESSION)?.profile = name.clone();
        self.bring_profile(&name);
        Ok(())
    }

    /// With the chained sessions that start from it. Gives all of them.
    pub fn delete_session(&mut self, id: SessionId) -> Result<Vec<SessionId>> {
        let assumer = Assumer::of(self.session(id).ok_or(NO_SESSION)?);
        Ok(self.remove_sessions(|s| {
            s.id == id || assumer.as_ref().is_some_and(|a| s.assumer() == Some(a))
        }))
    }

    pub fn add_profile(&mut self, name: ProfileName) -> Result<()> {
        if self.profiles.contains(&name) {
            return Err(Error::WrongInput("There is a profile with this name"));
        }
        self.profiles.push(name);
        Ok(())
    }

    /// The sessions of the profile follow.
    pub fn rename_profile(&mut self, from: &ProfileName, to: ProfileName) -> Result<()> {
        let index = self.changeable(from)?;
        if self.profiles.contains(&to) {
            return Err(Error::WrongInput("There is a profile with this name"));
        }
        self.move_sessions(from, &to);
        for segment in &mut self.segments {
            if segment.filter.profiles.remove(from) {
                segment.filter.profiles.insert(to.clone());
            }
        }
        self.profiles[index] = to;
        Ok(())
    }

    /// The sessions of the profile go to `default`.
    pub fn delete_profile(&mut self, name: &ProfileName) -> Result<()> {
        let index = self.changeable(name)?;
        self.move_sessions(name, &ProfileName::default());
        self.profiles.remove(index);
        Ok(())
    }

    fn changeable(&self, name: &ProfileName) -> Result<usize> {
        if name.is_default() {
            return Err(Error::WrongInput(
                "The profile default cannot be renamed or deleted",
            ));
        }
        let index = self.profiles.iter().position(|p| p == name);
        index.ok_or(NO_PROFILE)
    }

    fn move_sessions(&mut self, from: &ProfileName, to: &ProfileName) {
        for session in self.sessions.iter_mut().filter(|s| s.profile == *from) {
            session.profile = to.clone();
        }
        let remembered = self.integrations.iter_mut().flat_map(|i| &mut i.remembered);
        for session in remembered.filter(|r| r.profile == *from) {
            session.profile = to.clone();
        }
    }

    fn check_session(&self, session: &Session) -> Result<()> {
        session.check()?;
        if !self.profiles.contains(&session.profile) {
            return Err(NO_PROFILE);
        }
        match &session.kind {
            SessionKind::SingleSignOn { integration, .. }
            | SessionKind::IamRoleChained {
                assumer: Assumer::Role { integration, .. },
                ..
            } if self.integration(*integration).is_none() => Err(NO_INTEGRATION),
            SessionKind::Federated { address, .. } if self.address(*address).is_none() => {
                Err(NO_ADDRESS)
            }
            SessionKind::IamRoleChained {
                assumer: Assumer::Session(id),
                ..
            } => {
                // Also refuses a role of an integration by its number, and a chain of more than one.
                let can = |s: &Session| Assumer::of(s) == Some(Assumer::Session(*id));
                let can = self.session(*id).is_some_and(can);
                can.then_some(()).ok_or(NO_ASSUMER)
            }
            _ => Ok(()),
        }
    }

    /// What the form alone does not say.
    fn is_sound(&self) -> bool {
        let once = |i: usize| {
            let id = self.sessions[i].id;
            id.0 < self.next_id && self.sessions[..i].iter().all(|s| s.id != id)
        };
        let integration_once = |i: usize| {
            let id = self.integrations[i].id;
            id.0 < self.next_id && self.integrations[..i].iter().all(|other| other.id != id)
        };
        let address_once = |i: usize| {
            let Address { id, url, .. } = &self.addresses[i];
            id.0 < self.next_id
                && clean_url(url).as_ref() == Ok(url)
                && self.addresses[..i]
                    .iter()
                    .all(|a| a.id != *id && a.url != *url)
        };
        let segment_once = |i: usize| {
            let segment = &self.segments[i];
            check_segment(segment).is_ok()
                && self.segments[..i].iter().all(|s| s.name != segment.name)
        };
        let mut remembered = self.integrations.iter().flat_map(|i| &i.remembered);
        CONSOLE_HOURS.contains(&self.console_hours)
            && (0..self.segments.len()).all(segment_once)
            && check_region(&self.default_region).is_ok()
            && remembered.all(|r| self.profiles.contains(&r.profile))
            && self.integrations.iter().all(|i| i.check().is_ok())
            && (0..self.integrations.len()).all(integration_once)
            && (0..self.addresses.len()).all(address_once)
            && self.profiles.contains(&ProfileName::default())
            && self.sessions.iter().all(|s| self.check_session(s).is_ok())
            && (0..self.sessions.len()).all(once)
    }
}

fn check_segment(segment: &Segment) -> Result<()> {
    let name = &segment.name;
    if name.is_empty() || name.trim() != name || name.contains(char::is_control) {
        return Err(Error::WrongInput("A segment needs a name"));
    }
    if segment.filter.is_empty() {
        return Err(Error::WrongInput("A segment needs a filter"));
    }
    Ok(())
}

/// Whether the session is the one for the role.
fn is_of(session: &Session, id: IntegrationId, role: &AccountRole) -> bool {
    matches!(&session.kind, SessionKind::SingleSignOn { integration, account_id, role: name }
        if *integration == id && *account_id == role.account_id && *name == role.role)
}

const NO_INTEGRATION: Error = Error::WrongInput("There is no such integration");
const NO_ADDRESS: Error = Error::WrongInput("There is no such address");
const NO_SESSION: Error = Error::WrongInput("There is no such session");
const NO_ASSUMER: Error = Error::WrongInput("Choose the session it starts from");
const NO_PROFILE: Error = Error::WrongInput("There is no such profile");

/// The workspace and the folder it is kept in.
pub struct Store {
    folder: PathBuf,
    workspace: Workspace,
}

impl Store {
    pub fn open(folder: impl Into<PathBuf>) -> Result<Self> {
        let folder = folder.into();
        let workspace = load(&folder.join(FILE))?.unwrap_or_default();
        file::make_folder(&folder)?;
        Ok(Self { folder, workspace })
    }

    pub fn workspace(&self) -> &Workspace {
        &self.workspace
    }

    /// Changes and saves, or neither.
    pub fn change<T>(&mut self, change: impl FnOnce(&mut Workspace) -> Result<T>) -> Result<T> {
        let _lock = self.lock()?;
        let mut workspace = self.workspace.clone();
        let result = change(&mut workspace)?;
        self.save(workspace)?;
        Ok(result)
    }

    /// Under the lock the file decides which entries are ours: another Paguri may have written.
    pub(crate) fn lock(&mut self) -> Result<Lock> {
        let lock = Lock::take(&self.folder.join(LOCK))?;
        if let Some(saved) = load(&self.folder.join(FILE))? {
            self.workspace.owned = saved.owned;
        }
        Ok(lock)
    }

    /// Call it under the lock.
    pub(crate) fn save_owned(&mut self, owned: Vec<OwnedEntry>) -> Result<()> {
        let mut workspace = self.workspace.clone();
        workspace.owned = owned;
        self.save(workspace)
    }

    fn save(&mut self, workspace: Workspace) -> Result<()> {
        let path = self.folder.join(FILE);
        let content = serde_json::to_vec_pretty(&workspace)
            .map_err(|e| Error::not_writable(&path, &e.into()))?;
        let before = file::read(&path)?;
        if !file::replace(&path, before.as_deref(), &content)? {
            return Err(Error::InUse { path });
        }
        self.workspace = workspace;
        Ok(())
    }

    pub(crate) fn folder(&self) -> &Path {
        &self.folder
    }
}

fn load(path: &Path) -> Result<Option<Workspace>> {
    #[derive(Deserialize)]
    struct Version {
        version: u32,
    }

    let Some(content) = file::read(path)? else {
        return Ok(None);
    };
    let not_understood = |line, problem| Error::NotUnderstood {
        path: path.into(),
        line,
        problem,
    };
    // Not the message of `serde_json`: it can show what is in the file.
    let wrong_form = |e: serde_json::Error| not_understood(e.line(), "not the form Paguri writes");
    let Version { version } = serde_json::from_slice(&content).map_err(wrong_form)?;
    if version > VERSION {
        return Err(Error::NewerWorkspace { path: path.into() });
    }
    let workspace: Workspace = serde_json::from_slice(&content).map_err(wrong_form)?;
    if !workspace.is_sound() {
        return Err(not_understood(1, "its parts do not fit together"));
    }
    Ok(Some(workspace))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn name(name: &str) -> ProfileName {
        ProfileName::new(name).unwrap()
    }

    fn add(workspace: &mut Workspace, alias: &str, profile: &str) -> SessionId {
        let kind = SessionKind::IamUser { mfa_device: None };
        workspace
            .add_session(alias.into(), kind, name(profile), "eu-west-1".into())
            .unwrap()
    }

    #[test]
    fn is_kept_between_starts() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path().join("new")).unwrap();
        store
            .change(|w| {
                w.add_profile(name("shop-prod"))?;
                add(w, "Example Corp", "shop-prod");
                Ok(())
            })
            .unwrap();
        let again = Store::open(folder.path().join("new")).unwrap();
        assert_eq!(again.workspace(), store.workspace());
        assert_eq!(again.workspace().sessions().len(), 1);
    }

    #[test]
    fn the_method_is_kept_and_the_default_is_not_written() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path()).unwrap();
        for (method, written) in [
            (Method::CredentialProcess, true),
            (Method::CredentialFile, false),
        ] {
            let set = store.change(|w| {
                w.set_method(method);
                Ok(())
            });
            set.unwrap();
            let content = fs::read_to_string(folder.path().join(FILE)).unwrap();
            assert_eq!(content.contains("credential-process-method"), written);
            assert_eq!(content.contains("method"), written);
            let again = Store::open(folder.path()).unwrap();
            assert_eq!(again.workspace().method(), method);
        }
    }

    fn filter(profiles: &[&str]) -> Filter {
        Filter {
            profiles: profiles.iter().map(|p| name(p)).collect(),
            ..Filter::default()
        }
    }

    #[test]
    fn segments_and_the_console_are_kept() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path()).unwrap();
        let set = |store: &mut Store, hours, segment: bool| {
            let set = store.change(|w| {
                w.set_console_hours(hours)?;
                w.delete_segment("Production");
                if segment {
                    w.save_segment(" Production ", filter(&["shop-prod"]))?;
                }
                Ok(())
            });
            set.unwrap();
            let again = Store::open(folder.path()).unwrap();
            assert_eq!(again.workspace(), store.workspace());
            fs::read_to_string(folder.path().join(FILE)).unwrap()
        };
        let content = set(&mut store, 12, true);
        assert!(content.contains("console_hours") && content.contains("Production"));
        let content = set(&mut store, 1, false);
        assert!(!content.contains("console_hours") && !content.contains("segments"));
        for wrong in [0, 13] {
            assert!(store.change(|w| w.set_console_hours(wrong)).is_err());
        }
    }

    #[test]
    fn a_segment_is_there_once_and_needs_both() {
        let mut workspace = Workspace::default();
        for (name, wrong) in [
            (" ", filter(&["a"])),
            ("a\nb", filter(&["a"])),
            ("a", filter(&[])),
        ] {
            assert!(workspace.save_segment(name, wrong).is_err());
        }
        workspace.save_segment("First", filter(&["a"])).unwrap();
        workspace.save_segment("Second", filter(&["b"])).unwrap();
        workspace.save_segment("First", filter(&["c"])).unwrap();
        let [first, second] = workspace.segments() else {
            panic!("two")
        };
        assert_eq!((&*first.name, &first.filter), ("First", &filter(&["c"])));
        assert_eq!(second.name, "Second");
        assert!(workspace.is_sound());
        workspace.segments[1].name = "First".into();
        assert!(!workspace.is_sound());
    }

    #[test]
    fn a_segment_follows_a_profile_but_never_gets_wider() {
        let mut workspace = Workspace::default();
        workspace.add_profile(name("shop")).unwrap();
        workspace.save_segment("Shop", filter(&["shop"])).unwrap();
        workspace
            .rename_profile(&name("shop"), name("shop-prod"))
            .unwrap();
        assert_eq!(workspace.segments()[0].filter, filter(&["shop-prod"]));
        workspace.delete_profile(&name("shop-prod")).unwrap();
        assert_eq!(workspace.segments()[0].filter, filter(&["shop-prod"]));
        assert!(workspace.is_sound());
    }

    #[test]
    fn an_entry_says_when_it_is_in_the_config_file() {
        for config in [false, true] {
            let entry = OwnedEntry {
                file: "/x".into(),
                profile: name("p"),
                lines: Vec::new(),
                added_newline: false,
                created_file: false,
                config,
            };
            let text = serde_json::to_string(&entry).unwrap();
            assert_eq!(text.contains("config"), config);
            assert_eq!(serde_json::from_str::<OwnedEntry>(&text).unwrap(), entry);
        }
    }

    #[test]
    fn a_change_that_fails_changes_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path()).unwrap();
        let result = store.change(|w| {
            w.add_profile(name("a"))?;
            w.add_profile(name("a"))
        });
        assert!(result.is_err());
        assert_eq!(store.workspace(), &Workspace::default());
        assert!(!folder.path().join(FILE).exists());
    }

    #[test]
    fn a_newer_file_is_reported_and_left_alone() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE);
        let content = r#"{"version": 2, "something": "new"}"#;
        fs::write(&path, content).unwrap();
        let error = Store::open(folder.path()).err().unwrap();
        assert!(matches!(error, Error::NewerWorkspace { .. }));
        assert_eq!(fs::read_to_string(&path).unwrap(), content);
    }

    #[test]
    fn a_broken_file_is_reported_without_its_text() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE);
        let whole = serde_json::to_string(&Workspace::default()).unwrap();
        for content in [
            "".to_owned(),
            "hidden-value".into(),
            r#"{"version": "hidden-value"}"#.into(),
            whole.replace("us-east-1", "hidden value"),
            whole.replace("\"default\"", "\"hidden-value\""),
            whole.replace("\"owned\"", "\"hidden-value\""),
            whole.replace("\"owned\"", "\"method\": \"hidden-value\", \"owned\""),
            whole.replace("\"owned\"", "\"console_hours\": 13, \"owned\""),
            whole.replace(
                "\"owned\"",
                "\"segments\": [{\"name\": \"hidden\", \"filter\": {}}], \"owned\"",
            ),
        ] {
            fs::write(&path, &content).unwrap();
            let error = Store::open(folder.path()).err().unwrap();
            assert!(matches!(error, Error::NotUnderstood { .. }), "{content}");
            assert!(!format!("{error} {error:?}").contains("hidden"));
            assert_eq!(fs::read_to_string(&path).unwrap(), content);
        }
    }

    #[test]
    fn ids_are_not_used_again() {
        let mut workspace = Workspace::default();
        let first = add(&mut workspace, "a", "default");
        workspace.delete_session(first).unwrap();
        assert_ne!(add(&mut workspace, "b", "default"), first);
        assert!(workspace.delete_session(first).is_err());
    }

    #[test]
    fn a_session_needs_a_profile_that_exists() {
        let mut workspace = Workspace::default();
        let id = add(&mut workspace, "a", "default");
        let mut session = workspace.session(id).unwrap().clone();
        session.profile = name("missing");
        assert!(workspace.change_session(session.clone()).is_err());
        workspace.add_profile(name("missing")).unwrap();
        workspace.change_session(session).unwrap();
    }

    #[test]
    fn a_session_can_use_a_new_name() {
        let mut workspace = Workspace::default();
        let id = add(&mut workspace, "a", "default");
        for profile in ["shop-prod", "Shop-Prod", "shop-prod"] {
            workspace.use_profile(id, name(profile)).unwrap();
            assert_eq!(workspace.session(id).unwrap().profile, name(profile));
        }
        let all = ["default", "shop-prod", "Shop-Prod"].map(name);
        assert_eq!(workspace.profiles(), all, "each once, and case counts");

        workspace.delete_session(id).unwrap();
        assert!(workspace.use_profile(id, name("other")).is_err());
        assert_eq!(workspace.profiles(), all);
        assert!(workspace.is_sound());
    }

    #[test]
    fn the_default_region_is_for_new_sessions() {
        let mut workspace = Workspace::default();
        let id = company(&mut workspace);
        let list = roles(&[("Shop", SHOP, "Admin"), ("Shop", SHOP, "ReadOnly")]);
        workspace.sync(id, &list[..1]).unwrap();
        for wrong in ["", "eu west 1"] {
            assert!(workspace.set_default_region(wrong.into()).is_err());
        }
        assert_eq!(workspace.default_region(), "us-east-1");
        workspace.set_default_region("eu-west-1".into()).unwrap();
        workspace.sync(id, &list).unwrap();
        let expected = [
            "Shop Admin default us-east-1",
            "Shop ReadOnly default eu-west-1",
        ];
        assert_eq!(shown(&workspace), expected);
    }

    #[test]
    fn a_single_sign_on_session_needs_its_integration() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path()).unwrap();
        let add_role = |w: &mut Workspace, integration| {
            let kind = SessionKind::SingleSignOn {
                integration,
                account_id: "111122223333".into(),
                role: "ReadOnlyAccess".into(),
            };
            w.add_session("Shop".into(), kind, name("default"), "eu-west-1".into())
        };
        assert!(store.change(|w| add_role(w, IntegrationId(1))).is_err());
        store
            .change(|w| {
                let url = "https://example.awsapps.com/start/#/";
                let id = w.add_integration("Example Corp".into(), url, "eu-west-1".into())?;
                assert_ne!(add_role(w, id)?.0, id.0);
                Ok(())
            })
            .unwrap();
        let again = Store::open(folder.path()).unwrap();
        assert_eq!(again.workspace(), store.workspace());
        let integration = &again.workspace().integrations()[0];
        assert_eq!(integration.start_url, "https://example.awsapps.com/start");
    }

    const URL: &str = "https://login.example.com/saml/aws";

    fn federated(alias: &str) -> Draft {
        federated_at(alias, &format!(" {URL} "))
    }

    fn federated_at(alias: &str, url: &str) -> Draft {
        let access = Access::Federated {
            url: url.into(),
            role_arn: "arn:aws:iam::111122223333:role/Developer\n".into(),
            provider_arn: " arn:aws:iam::111122223333:saml-provider/Example".into(),
        };
        draft(alias, access)
    }

    fn draft(alias: &str, access: Access) -> Draft {
        Draft {
            alias: alias.into(),
            profile: name("example"),
            region: "ap-southeast-1".into(),
            access,
        }
    }

    fn user(alias: &str) -> Draft {
        let mfa_device = " GAHT12345678 ".into();
        draft(alias, Access::User { mfa_device })
    }

    fn chained(alias: &str, assumer: &Assumer) -> Draft {
        let access = Access::Chained {
            assumer: assumer.clone(),
            role_arn: " arn:aws:iam::444455556666:role/Audit ".into(),
            role_session_name: " ".into(),
        };
        draft(alias, access)
    }

    #[test]
    fn a_chained_session_starts_from_a_role_or_a_session() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path()).unwrap();
        let ids = store.change(|w| {
            let company = company(w);
            w.sync(company, &roles(&[("Shop", SHOP, "Admin")]))?;
            let assumers = [
                w.sessions()[0].id(),
                w.add_draft(federated("Platform"))?,
                w.add_draft(user("CI"))?,
            ];
            for id in assumers {
                let assumer = Assumer::of(w.session(id).unwrap()).unwrap();
                w.add_draft(chained("Billing", &assumer))?;
            }
            Ok(assumers)
        });
        let ids = ids.unwrap();
        let again = Store::open(folder.path()).unwrap();
        let workspace = again.workspace();
        assert_eq!(workspace, store.workspace());
        for (chained, assumer) in workspace.sessions()[3..].iter().zip(ids) {
            let found = workspace.assumer_of(chained).unwrap();
            assert_eq!(found.kind, workspace.session(assumer).unwrap().kind);
            assert!(workspace.assumer_of(&found).is_none());
            assert!(Assumer::of(chained).is_none());
            assert!(
                matches!(&chained.kind, SessionKind::IamRoleChained { role_arn, role_session_name: None, .. }
                if role_arn.ends_with("/Audit"))
            );
        }
        let ci = workspace.session(ids[2]).unwrap();
        assert!(
            matches!(&ci.kind, SessionKind::IamUser { mfa_device: Some(d) } if d == "GAHT12345678")
        );

        // By number only what was made by hand and is not chained itself.
        let chain = workspace.sessions()[3].id();
        for wrong in [ids[0], chain, SessionId(999)] {
            let new = chained("Wrong", &Assumer::Session(wrong));
            assert!(store.change(|w| w.add_draft(new)).is_err());
        }
        let nowhere = Assumer::Role {
            integration: IntegrationId(999),
            account_id: SHOP.into(),
            role: "Admin".into(),
        };
        assert!(
            store
                .change(|w| w.add_draft(chained("Wrong", &nowhere)))
                .is_err()
        );
        let edit = |w: &mut Workspace| w.edit_with_draft(chain, user("CI"));
        assert!(store.change(edit).is_err(), "another access method");
        assert_eq!(store.workspace(), again.workspace());
    }

    #[test]
    fn what_starts_from_a_session_goes_with_it() {
        let mut workspace = Workspace::default();
        let id = company(&mut workspace);
        let list = roles(&[("Shop", SHOP, "Admin"), ("Shop", SHOP, "ReadOnly")]);
        workspace.sync(id, &list).unwrap();
        let ci = workspace.add_draft(user("CI")).unwrap();
        let mut from = |session: SessionId| {
            let assumer = Assumer::of(workspace.session(session).unwrap()).unwrap();
            workspace.add_draft(chained("Billing", &assumer)).unwrap()
        };
        let (of_user, admin) = (from(ci), from(SessionId(2)));
        let read_only = from(SessionId(3));
        assert_eq!(workspace.delete_session(ci), Ok(vec![ci, of_user]));

        // A logout and a sync leave them, and give them their assumer back.
        workspace.forget_sessions(id).unwrap();
        assert_eq!(workspace.sessions().len(), 2);
        assert!(workspace.is_sound());
        workspace.sync(id, &list).unwrap();
        let new = workspace.sessions()[2].id();
        assert_eq!(workspace.delete_session(new), Ok(vec![admin, new]));
        // The role is gone.
        workspace.sync(id, &[]).unwrap();
        assert_eq!(workspace.sessions().len(), 1);
        assert!(workspace.is_sound());
        assert_eq!(workspace.delete_integration(id), Ok(vec![read_only]));
        assert!(workspace.sessions().is_empty());
    }

    #[test]
    fn a_federated_session_brings_its_address_and_profile() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path()).unwrap();
        let id = store.change(|w| w.add_draft(federated("Shop"))).unwrap();
        store.change(|w| w.add_draft(federated("Data"))).unwrap();
        let again = Store::open(folder.path()).unwrap();
        let workspace = again.workspace();
        assert_eq!(workspace, store.workspace());
        assert_eq!(workspace.addresses().len(), 1);
        assert_eq!(workspace.addresses()[0].url(), URL);
        assert!(!workspace.addresses()[0].logged_in());
        assert_eq!(workspace.profiles().len(), 2);
        let session = workspace.session(id).unwrap();
        assert_eq!(session.address(), Some(workspace.addresses()[0].id()));
        assert!(session.integration().is_none());
        let expected = "arn:aws:iam::111122223333:role/Developer";
        assert!(
            matches!(&session.kind, SessionKind::Federated { role_arn, .. } if role_arn == expected)
        );
    }

    #[test]
    fn a_wrong_federated_session_changes_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path()).unwrap();
        let id = store.change(|w| w.add_draft(federated("Shop"))).unwrap();
        let before = store.workspace().clone();
        for wrong in [
            |d: &mut Draft, _: [&mut String; 3]| d.alias = " ".into(),
            |d: &mut Draft, _: [&mut String; 3]| d.region = "eu west".into(),
            |_: &mut Draft, [url, ..]: [&mut String; 3]| *url = "http://login.example.com".into(),
            |_: &mut Draft, [_, role, _]: [&mut String; 3]| *role = "Developer".into(),
            |_: &mut Draft, [.., p]: [&mut String; 3]| *p = p.replace("1111", "2222"),
        ] {
            let mut new = federated_at("New", "https://other.example.com");
            new.profile = name("new");
            let mut access = new.access.clone();
            if let Access::Federated {
                url,
                role_arn,
                provider_arn,
            } = &mut access
            {
                wrong(&mut new, [url, role_arn, provider_arn]);
            }
            new.access = access;
            assert!(store.change(|w| w.add_draft(new.clone())).is_err());
            assert!(store.change(|w| w.edit_with_draft(id, new)).is_err());
            assert_eq!(store.workspace(), &before);
        }
    }

    #[test]
    fn a_federated_session_is_edited() {
        let mut workspace = Workspace::default();
        let id = workspace.add_draft(federated("Shop")).unwrap();
        let mut session = workspace.session(id).unwrap().clone();
        session.pinned = true;
        workspace.change_session(session).unwrap();
        let mut new = federated_at("Shop Production", "https://other.example.com");
        new.profile = name("shop-prod");
        workspace.edit_with_draft(id, new).unwrap();
        let session = workspace.session(id).unwrap();
        assert!(session.pinned);
        assert_eq!(session.alias, "Shop Production");
        assert_eq!(session.profile, name("shop-prod"));
        assert_eq!(session.address(), Some(workspace.addresses()[1].id()));
        assert!(workspace.is_sound());

        let other = add(&mut workspace, "CI", "default");
        assert!(workspace.edit_with_draft(other, federated("CI")).is_err());
    }

    #[test]
    fn an_address_is_edited_and_deleted() {
        let mut workspace = Workspace::default();
        let session = workspace.add_draft(federated("Shop")).unwrap();
        let used = workspace.addresses()[0].id();
        let other = workspace.add_address("https://sso.example.org/").unwrap();
        assert!(workspace.add_address(URL).is_err());
        assert!(workspace.add_address("sso.example.org").is_err());
        assert!(workspace.edit_address(other, URL).is_err());

        workspace.note_login(used, true).unwrap();
        workspace.edit_address(used, URL).unwrap();
        assert!(workspace.address(used).unwrap().logged_in(), "the same");
        workspace
            .edit_address(used, "https://new.example.com")
            .unwrap();
        assert!(!workspace.address(used).unwrap().logged_in());
        assert_eq!(workspace.session(session).unwrap().address(), Some(used));

        let error = workspace.delete_address(used).unwrap_err();
        assert_eq!(error.to_string(), "Sessions use this address: Shop");
        workspace.delete_address(other).unwrap();
        workspace.delete_session(session).unwrap();
        workspace.delete_address(used).unwrap();
        assert!(workspace.delete_address(used).is_err());
        assert!(workspace.note_login(used, true).is_err());
        assert!(workspace.addresses().is_empty());
        assert!(workspace.is_sound());
    }

    #[test]
    fn a_file_without_addresses_is_understood() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(FILE);
        let content = serde_json::to_string(&Workspace::default()).unwrap();
        assert!(!content.contains("addresses"));
        fs::write(&path, &content).unwrap();
        let mut store = Store::open(folder.path()).unwrap();
        assert!(store.workspace().addresses().is_empty());

        // One that is there twice is not.
        store.change(|w| w.add_draft(federated("Shop"))).unwrap();
        let saved = store.workspace().clone();
        let mut twice = saved.clone();
        twice.addresses.push(twice.addresses[0].clone());
        assert!(!twice.is_sound());
        let mut without = saved;
        without.addresses.clear();
        assert!(!without.is_sound());
    }

    #[test]
    fn default_stays() {
        let mut workspace = Workspace::default();
        let default = ProfileName::default();
        assert!(workspace.delete_profile(&default).is_err());
        assert!(workspace.rename_profile(&default, name("a")).is_err());
        assert!(workspace.add_profile(default).is_err());
    }

    #[test]
    fn sessions_follow_their_profile() {
        let mut workspace = Workspace::default();
        workspace.add_profile(name("a")).unwrap();
        let id = add(&mut workspace, "x", "a");
        assert!(
            workspace
                .rename_profile(&name("a"), ProfileName::default())
                .is_err()
        );
        workspace.rename_profile(&name("a"), name("b")).unwrap();
        assert_eq!(workspace.session(id).unwrap().profile, name("b"));
        workspace.delete_profile(&name("b")).unwrap();
        assert!(workspace.session(id).unwrap().profile.is_default());
        assert_eq!(workspace.profiles(), [ProfileName::default()]);
    }
    /// Name of the account, its number, role.
    fn roles(roles: &[(&str, &str, &str)]) -> Vec<AccountRole> {
        let role = |&(name, id, role): &(&str, &str, &str)| AccountRole {
            account_name: name.into(),
            account_id: id.into(),
            role: role.into(),
        };
        roles.iter().map(role).collect()
    }

    const SHOP: &str = "111122223333";
    const DATA: &str = "444455556666";

    fn company(workspace: &mut Workspace) -> IntegrationId {
        let url = "https://example.awsapps.com/start";
        let added = workspace.add_integration("Example Corp".into(), url, "eu-west-1".into());
        added.unwrap()
    }

    /// Alias, role, profile, region, pin.
    fn shown(workspace: &Workspace) -> Vec<String> {
        let sessions = workspace.sessions().iter();
        let line = |s: &Session| {
            let role = crate::list::Column::Role.text(s);
            let pin = if s.pinned { " pinned" } else { "" };
            format!("{} {role} {} {}{pin}", s.alias, s.profile, s.region)
        };
        sessions.map(line).collect()
    }

    /// Gives the first session a profile, a region and a pin.
    fn set(workspace: &mut Workspace) -> SessionId {
        workspace.add_profile(name("shop-prod")).unwrap();
        let mut session = workspace.sessions()[0].clone();
        session.profile = name("shop-prod");
        session.region = "ap-southeast-1".into();
        session.pinned = true;
        workspace.change_session(session.clone()).unwrap();
        session.id()
    }

    #[test]
    fn a_first_sync_makes_a_session_of_every_role() {
        let mut workspace = Workspace::default();
        let (one, two) = (company(&mut workspace), company(&mut workspace));
        let list = roles(&[
            ("Shop", SHOP, "ReadOnly"),
            ("Data", DATA, "Admin"),
            ("Shop", SHOP, "Admin"),
            ("Shop", SHOP, "Admin"),
        ]);
        assert_eq!(workspace.sync(one, &list), Ok(Vec::new()));
        let expected = [
            "Data Admin default us-east-1",
            "Shop Admin default us-east-1",
            "Shop ReadOnly default us-east-1",
        ];
        assert_eq!(shown(&workspace), expected);
        // Another integration with the same start URL has its own.
        workspace.sync(two, &list).unwrap();
        assert_eq!(workspace.sessions().len(), 6);
        assert!(workspace.is_sound());
    }

    #[test]
    fn a_sync_keeps_what_the_person_set() {
        let mut workspace = Workspace::default();
        let (id, other) = (company(&mut workspace), company(&mut workspace));
        let list = roles(&[("Shop", SHOP, "Admin"), ("Shop", SHOP, "ReadOnly")]);
        workspace.sync(id, &list).unwrap();
        workspace.sync(other, &list[..1]).unwrap();
        let own = add(&mut workspace, "CI", "default");
        let kept = set(&mut workspace);
        let goes = workspace.sessions()[1].id();

        let list = roles(&[("Data", DATA, "Admin"), ("Shop Production", SHOP, "Admin")]);
        assert_eq!(workspace.sync(id, &list), Ok(vec![goes]));
        assert_eq!(workspace.sessions()[0].id(), kept);
        assert!(workspace.session(own).is_some());
        let expected = [
            "Shop Production Admin shop-prod ap-southeast-1 pinned",
            "Shop Admin default us-east-1",
            "CI  default eu-west-1",
            "Data Admin default us-east-1",
        ];
        assert_eq!(shown(&workspace), expected);

        // A deleted one returns, as new.
        workspace.delete_session(kept).unwrap();
        workspace.sync(id, &list).unwrap();
        let last = "Shop Production Admin default us-east-1";
        assert_eq!(shown(&workspace).last().unwrap(), last);

        assert_eq!(workspace.sync(id, &[]).unwrap().len(), 2);
        assert_eq!(workspace.sessions().len(), 2, "those of others");
    }

    #[test]
    fn a_logout_remembers_for_the_next_sync() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path()).unwrap();
        let list = roles(&[("Shop", SHOP, "Admin"), ("Shop", SHOP, "ReadOnly")]);
        let change = |w: &mut Workspace| {
            let id = company(w);
            w.sync(id, &list)?;
            set(w);
            assert_eq!(w.forget_sessions(id)?.len(), 2);
            assert!(w.sessions().is_empty());
            // Once more forgets nothing.
            assert!(w.forget_sessions(id)?.is_empty());
            Ok(id)
        };
        let id = store.change(change).unwrap();
        let again = Store::open(folder.path()).unwrap();
        assert_eq!(again.workspace(), store.workspace());

        let after = |change: &dyn Fn(&mut Workspace)| {
            let mut workspace = again.workspace().clone();
            change(&mut workspace);
            assert!(workspace.is_sound());
            workspace.sync(id, &list).unwrap();
            assert!(workspace.integrations()[0].remembered.is_empty());
            shown(&workspace)
        };
        let second = "Shop ReadOnly default us-east-1";
        let first = "Shop Admin shop-prod ap-southeast-1 pinned";
        assert_eq!(after(&|_| {}), [first, second]);
        let renamed = after(&|w| w.rename_profile(&name("shop-prod"), name("x")).unwrap());
        assert_eq!(renamed, ["Shop Admin x ap-southeast-1 pinned", second]);
        let deleted = after(&|w| w.delete_profile(&name("shop-prod")).unwrap());
        assert_eq!(
            deleted,
            ["Shop Admin default ap-southeast-1 pinned", second]
        );
    }

    #[test]
    fn what_a_person_was_told_of_versions_is_kept() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path()).unwrap();
        assert!(store.workspace().looks_for_versions());
        assert_eq!(store.workspace().told_version(), None);
        let change = |w: &mut Workspace| {
            w.set_look_for_versions(false);
            w.set_told_version("0.2.0".into());
            w.set_skipped_version("0.3.0".into());
            w.set_failed_version("0.4.0".into());
            Ok(())
        };
        store.change(change).unwrap();
        drop(store);
        let store = Store::open(folder.path()).unwrap();
        assert!(!store.workspace().looks_for_versions());
        assert_eq!(store.workspace().told_version(), Some("0.2.0"));
        assert_eq!(store.workspace().skipped_version(), Some("0.3.0"));
        assert_eq!(store.workspace().failed_version(), Some("0.4.0"));
    }

    #[test]
    fn an_integration_is_renamed_and_deleted() {
        let mut workspace = Workspace::default();
        let (id, other) = (company(&mut workspace), company(&mut workspace));
        let list = roles(&[("Shop", SHOP, "Admin")]);
        workspace.sync(id, &list).unwrap();
        workspace.sync(other, &list).unwrap();
        assert!(workspace.rename_integration(id, " ".into()).is_err());
        workspace.rename_integration(id, "Labs".into()).unwrap();
        assert_eq!(workspace.integration(id).unwrap().alias, "Labs");
        assert_eq!(workspace.sessions().len(), 2);

        let gone = workspace.delete_integration(id).unwrap();
        assert_eq!(gone.len(), 1);
        assert!(workspace.integration(id).is_none());
        assert_eq!(workspace.sessions()[0].integration(), Some(other));
        assert!(workspace.delete_integration(id).is_err());
        assert!(workspace.sync(id, &list).is_err());
    }
}
