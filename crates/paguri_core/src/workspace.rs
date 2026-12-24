//! `workspace.json`: sessions, integrations, profiles, options, and what Paguri wrote to the AWS files. No secrets.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::file::{self, Lock};
use crate::integration::{Integration, IntegrationId, clean_start_url};
use crate::profile::ProfileName;
use crate::session::{Session, SessionId, SessionKind, check_region};
use crate::{Error, Result};

const VERSION: u32 = 1;
const FILE: &str = "workspace.json";
const LOCK: &str = "aws-files.lock";
const DEFAULT_REGION: &str = "us-east-1";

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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    version: u32,
    next_id: u64,
    default_region: String,
    profiles: Vec<ProfileName>,
    integrations: Vec<Integration>,
    sessions: Vec<Session>,
    pub(crate) owned: Vec<OwnedEntry>,
}

impl Default for Workspace {
    fn default() -> Self {
        Self {
            version: VERSION,
            next_id: 1,
            default_region: DEFAULT_REGION.into(),
            profiles: vec![ProfileName::default()],
            integrations: Vec::new(),
            sessions: Vec::new(),
            owned: Vec::new(),
        }
    }
}

impl Workspace {
    pub fn default_region(&self) -> &str {
        &self.default_region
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
        };
        integration.check()?;
        self.next_id += 1;
        let id = integration.id;
        self.integrations.push(integration);
        Ok(id)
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

    pub fn delete_session(&mut self, id: SessionId) -> Result<()> {
        let index = self.sessions.iter().position(|s| s.id == id);
        self.sessions.remove(index.ok_or(NO_SESSION)?);
        Ok(())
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
    }

    fn check_session(&self, session: &Session) -> Result<()> {
        session.check()?;
        if !self.profiles.contains(&session.profile) {
            return Err(NO_PROFILE);
        }
        match session.kind {
            SessionKind::SingleSignOn { integration, .. }
                if self.integration(integration).is_none() =>
            {
                Err(Error::WrongInput("There is no such integration"))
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
        check_region(&self.default_region).is_ok()
            && self.integrations.iter().all(|i| i.check().is_ok())
            && (0..self.integrations.len()).all(integration_once)
            && self.profiles.contains(&ProfileName::default())
            && self.sessions.iter().all(|s| self.check_session(s).is_ok())
            && (0..self.sessions.len()).all(once)
    }
}

const NO_SESSION: Error = Error::WrongInput("There is no such session");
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
        let kind = SessionKind::IamUser;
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
}
