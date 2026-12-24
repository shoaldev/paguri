//! Log in, sync, log out, and notice the end of a login (005, contracts/service.md).

use std::collections::{HashMap, VecDeque};
use std::time::SystemTime;

use paguri_aws::{Code, SignIn};
use paguri_core::integration::{AccountRole, Integration, IntegrationId};
use paguri_core::keys::pause_after;
use paguri_core::session::Session;
use paguri_core::workspace::Workspace;
use tokio::task::AbortHandle;

use crate::sessions::{Answer as RunnerAnswer, Runner};
use crate::sso::{BEFORE_THE_END, Login};
use crate::{About, Error, Event, Kind, Link, Step, Waiting};

#[derive(Default)]
pub(crate) struct Integrations {
    known: HashMap<IntegrationId, Known>,
    /// Two codes on the screen could not be told apart in the browser.
    attempt: Option<Attempt>,
    queue: VecDeque<Owner>,
}

#[derive(Default)]
struct Known {
    login: Option<Login>,
    /// Goes up with every login and every end of one, so that an answer about an older one is
    /// recognized.
    number: u64,
    work: Option<Work>,
    /// Whether the person knows that it ends.
    told: bool,
    extending: bool,
    failures: u32,
    /// After a failure to extend it.
    not_before: Option<SystemTime>,
}

/// Whose login it is.
#[derive(Clone, PartialEq, Eq)]
enum Owner {
    New {
        alias: String,
        start_url: String,
        region: String,
    },
    Integration(IntegrationId),
}

struct Attempt {
    request: u64,
    owner: Owner,
    code: Option<Code>,
    _task: Task,
}

struct Work {
    request: u64,
    kind: WorkKind,
    _task: Task,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WorkKind {
    /// Keeps the login that has just come.
    Keep,
    Sync {
        after_login: bool,
    },
    LogOut {
        delete: bool,
    },
}

/// Ends with the one who waits for it.
struct Task(AbortHandle);

impl Drop for Task {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub(crate) enum Answer {
    /// What the keychain had at the start.
    Found(IntegrationId, Option<Login>),
    Code(u64, Code),
    SignedIn(u64, Result<SignIn, Error>),
    Kept(IntegrationId, u64, Result<Login, Error>),
    Roles(IntegrationId, u64, Result<Vec<AccountRole>, Error>),
    SignedOut(IntegrationId, u64, Result<(), Error>),
    /// With the number of the login.
    Extended(IntegrationId, u64, Result<Login, Error>),
}

impl Integrations {
    pub(crate) fn waiting(&self) -> Option<Waiting> {
        let attempt = self.attempt.as_ref()?;
        Some(Waiting {
            integration: match attempt.owner {
                Owner::New { .. } => None,
                Owner::Integration(id) => Some(id),
            },
            code: attempt.code.clone(),
        })
    }

    fn number(&self, id: IntegrationId) -> u64 {
        self.known.get(&id).map_or(0, |k| k.number)
    }

    pub(crate) fn is_login(&self, id: IntegrationId, number: u64) -> bool {
        self.number(id) == number
    }

    pub(crate) fn has_login(&self, id: IntegrationId) -> bool {
        self.known.get(&id).is_some_and(|k| k.login.is_some())
    }

    fn work(&self, id: IntegrationId) -> Option<WorkKind> {
        let work = self.known.get(&id)?.work.as_ref();
        work.map(|w| w.kind)
    }

    fn logs_in(&self, owner: &Owner) -> bool {
        self.attempt.as_ref().is_some_and(|a| a.owner == *owner) || self.queue.contains(owner)
    }

    fn link(&self, id: IntegrationId) -> Link {
        if self.work(id).is_some() || self.logs_in(&Owner::Integration(id)) {
            return Link::Busy;
        }
        if self.has_login(id) {
            Link::LoggedIn
        } else {
            Link::LoggedOut
        }
    }

    /// The work this answer belongs to, which is over with it.
    fn finish(&mut self, id: IntegrationId, request: u64) -> Option<WorkKind> {
        let known = self.known.get_mut(&id)?;
        let work = known.work.take_if(|w| w.request == request)?;
        Some(work.kind)
    }
}

impl Runner {
    pub(crate) fn links(&self) -> Vec<(Integration, Link)> {
        let integrations = self.store.workspace().integrations().iter();
        let link = |i: &Integration| (i.clone(), self.integrations.link(i.id()));
        integrations.map(link).collect()
    }

    /// Of the integration of the session; 0 without one.
    pub(crate) fn login_number(&self, session: &Session) -> u64 {
        let id = session.integration();
        id.map_or(0, |id| self.integrations.number(id))
    }

    pub(crate) fn logs_out(&self, id: IntegrationId) -> bool {
        matches!(self.integrations.work(id), Some(WorkKind::LogOut { .. }))
    }

    /// Answers with what the future gives, unless the task is dropped before.
    fn spawn(&self, work: impl Future<Output = Answer> + Send + 'static) -> Task {
        let answer = self.answer.clone();
        let task = tokio::spawn(async move {
            let _ = answer.send(RunnerAnswer::Integration(work.await));
        });
        Task(task.abort_handle())
    }

    fn begin(&mut self, id: IntegrationId, kind: WorkKind, request: u64, task: Task) {
        let known = self.integrations.known.entry(id).or_default();
        known.work = Some(Work {
            request,
            kind,
            _task: task,
        });
    }

    /// Without a request: a restart must not need a network to show who is logged in.
    pub(crate) fn read_logins(&mut self) {
        for integration in self.store.workspace().integrations().to_vec() {
            let (sso, answer) = (self.config.sso.clone(), self.answer.clone());
            tokio::spawn(async move {
                // A locked keychain says so when it is needed.
                let login = sso.login(&integration).await.ok().flatten();
                let found = Answer::Found(integration.id(), login);
                let _ = answer.send(RunnerAnswer::Integration(found));
            });
        }
    }

    pub(crate) fn add_integration(&mut self, alias: String, start_url: String, region: String) {
        // The rules are those of the workspace; it is added when AWS knows the address.
        let mut workspace = self.store.workspace().clone();
        let added = workspace.add_integration(alias, &start_url, region);
        let added = added.map(|id| workspace.integration(id).cloned());
        let integration = match added {
            Ok(Some(integration)) => integration,
            Ok(None) => return,
            Err(error) => return self.fail(About::NewIntegration, error),
        };
        self.queue(Owner::New {
            alias: integration.alias,
            start_url: integration.start_url,
            region: integration.region,
        });
    }

    pub(crate) fn sync(&mut self, id: IntegrationId) {
        if self.integrations.link(id) != Link::Busy {
            self.get_roles(id, false);
        }
    }

    fn get_roles(&mut self, id: IntegrationId, after_login: bool) {
        let Some(integration) = self.store.workspace().integration(id).cloned() else {
            return;
        };
        let request = self.next_request();
        let sso = self.config.sso.clone();
        let task =
            self.spawn(async move { Answer::Roles(id, request, sso.roles(&integration).await) });
        self.begin(id, WorkKind::Sync { after_login }, request, task);
    }

    pub(crate) fn log_in(&mut self, id: IntegrationId) {
        if self.store.workspace().integration(id).is_none() || self.logs_out(id) {
            return;
        }
        // A sync follows the login.
        if let Some(known) = self.integrations.known.get_mut(&id) {
            known.work = None;
        }
        self.queue(Owner::Integration(id));
    }

    /// A login that is being kept will do.
    pub(crate) fn log_in_for_start(&mut self, id: IntegrationId) {
        if self.integrations.work(id) != Some(WorkKind::Keep) {
            self.log_in(id);
        }
    }

    fn queue(&mut self, owner: Owner) {
        if !self.integrations.logs_in(&owner) {
            self.integrations.queue.push_back(owner);
            self.next_login();
        }
    }

    fn next_login(&mut self) {
        while self.integrations.attempt.is_none()
            && let Some(owner) = self.integrations.queue.pop_front()
        {
            let (start_url, region) = match &owner {
                Owner::New {
                    start_url, region, ..
                } => (start_url.clone(), region.clone()),
                Owner::Integration(id) => match self.store.workspace().integration(*id) {
                    Some(i) => (i.start_url.clone(), i.region.clone()),
                    None => continue,
                },
            };
            let request = self.next_request();
            let (sso, answer) = (self.config.sso.clone(), self.answer.clone());
            let task = self.spawn(async move {
                let show = |code| {
                    let code = Answer::Code(request, code);
                    let _ = answer.send(RunnerAnswer::Integration(code));
                };
                Answer::SignedIn(request, sso.sign_in(&start_url, &region, show).await)
            });
            self.integrations.attempt = Some(Attempt {
                request,
                owner,
                code: None,
                _task: task,
            });
        }
    }

    pub(crate) fn cancel_log_in(&mut self) {
        let attempt = self.integrations.attempt.take().map(|a| a.owner);
        let queue = std::mem::take(&mut self.integrations.queue);
        for owner in attempt.into_iter().chain(queue) {
            if let Owner::Integration(id) = owner {
                self.give_up_starts(id);
            }
        }
    }

    /// Sessions that waited for a login that did not come.
    fn give_up_starts(&mut self, id: IntegrationId) {
        for session in self.waiting_for(id) {
            self.runs.remove(&session);
        }
    }

    pub(crate) fn log_out(&mut self, id: IntegrationId, delete: bool) {
        let Some(integration) = self.store.workspace().integration(id).cloned() else {
            return;
        };
        if self.logs_out(id) {
            return;
        }
        let owner = Owner::Integration(id);
        self.integrations.attempt.take_if(|a| a.owner == owner);
        self.integrations.queue.retain(|o| *o != owner);
        let sessions = self.store.workspace().sessions().iter();
        let sessions = sessions.filter(|s| s.integration() == Some(id));
        for session in sessions.map(Session::id).collect::<Vec<_>>() {
            self.stop(session);
        }
        let request = self.next_request();
        let sso = self.config.sso.clone();
        let task = self
            .spawn(async move { Answer::SignedOut(id, request, sso.sign_out(&integration).await) });
        self.begin(id, WorkKind::LogOut { delete }, request, task);
        self.next_login();
    }

    pub(crate) fn integration_answered(&mut self, answer: Answer) {
        match answer {
            Answer::Found(id, login) => {
                let now = (self.config.now)();
                let known = self.integrations.known.entry(id).or_default();
                if known.number == 0 {
                    known.login = login.filter(|l| l.extends || l.ends_at > now);
                }
            }
            Answer::Code(request, code) => self.code_came(request, code),
            Answer::SignedIn(request, result) => self.signed_in(request, result),
            Answer::Kept(id, request, result) => self.kept(id, request, result),
            Answer::Roles(id, request, result) => self.roles_came(id, request, result),
            Answer::SignedOut(id, request, result) => self.signed_out(id, request, result),
            Answer::Extended(id, number, result) => self.extended(id, number, result),
        }
    }

    /// AWS knows the address, so a new integration can be added.
    fn code_came(&mut self, request: u64, code: Code) {
        let attempt = self.integrations.attempt.as_mut();
        let Some(attempt) = attempt.filter(|a| a.request == request) else {
            return;
        };
        attempt.code = Some(code);
        if let Owner::New {
            alias,
            start_url,
            region,
        } = attempt.owner.clone()
        {
            let add = |w: &mut Workspace| w.add_integration(alias, &start_url, region);
            match self.store.change(add) {
                Ok(id) => attempt.owner = Owner::Integration(id),
                Err(error) => {
                    self.integrations.attempt = None;
                    self.fail(About::NewIntegration, error);
                    self.next_login();
                }
            }
        }
    }

    fn signed_in(&mut self, request: u64, result: Result<SignIn, Error>) {
        let attempt = &mut self.integrations.attempt;
        let Some(attempt) = attempt.take_if(|a| a.request == request) else {
            return;
        };
        match (attempt.owner, result) {
            (Owner::New { .. }, Err(error)) => self.fail(About::NewIntegration, error),
            // The code comes before the sign-in, and adds it.
            (Owner::New { .. }, Ok(_)) => {}
            (Owner::Integration(id), Err(error)) => {
                self.give_up_starts(id);
                self.fail(About::Integration(id, Step::LogIn), error);
            }
            (Owner::Integration(id), Ok(sign_in)) => {
                if let Some(integration) = self.store.workspace().integration(id).cloned() {
                    let request = self.next_request();
                    let sso = self.config.sso.clone();
                    let task = self.spawn(async move {
                        Answer::Kept(id, request, sso.keep(&integration, &sign_in).await)
                    });
                    self.begin(id, WorkKind::Keep, request, task);
                }
            }
        }
        self.next_login();
    }

    fn kept(&mut self, id: IntegrationId, request: u64, result: Result<Login, Error>) {
        if self.integrations.finish(id, request).is_none() {
            return;
        }
        match result {
            Ok(login) => {
                let known = self.integrations.known.entry(id).or_default();
                *known = Known {
                    login: Some(login),
                    number: known.number + 1,
                    ..Known::default()
                };
                self.ask_after_login(id);
                self.get_roles(id, true);
            }
            Err(error) => {
                self.give_up_starts(id);
                self.fail(About::Integration(id, Step::LogIn), error);
            }
        }
    }

    fn roles_came(
        &mut self,
        id: IntegrationId,
        request: u64,
        result: Result<Vec<AccountRole>, Error>,
    ) {
        let Some(work) = self.integrations.finish(id, request) else {
            return;
        };
        let after_login = work == WorkKind::Sync { after_login: true };
        let about = About::Integration(id, Step::Sync);
        let roles = match result {
            Ok(roles) => roles,
            Err(error) if error.kind() == Kind::NotSignedIn && !after_login => {
                self.login_ended(id);
                return self.log_in(id);
            }
            Err(error) => return self.fail(about, error),
        };
        match self.store.change(|w| w.sync(id, &roles)) {
            Ok(gone) => {
                for session in gone {
                    self.stop(session);
                }
                if roles.is_empty() {
                    self.send(Event::NoRoles(id));
                }
            }
            Err(error) => self.fail(about, error),
        }
    }

    fn signed_out(&mut self, id: IntegrationId, request: u64, result: Result<(), Error>) {
        let Some(WorkKind::LogOut { delete }) = self.integrations.finish(id, request) else {
            return;
        };
        let about = About::Integration(id, Step::LogOut);
        let told = match result {
            // The login is still there, and nobody could find it without its integration.
            Err(error) if error.kind() == Kind::KeychainUnavailable => {
                return self.fail(about, error);
            }
            told => told,
        };
        let known = self.integrations.known.entry(id).or_default();
        *known = Known {
            number: known.number + 1,
            ..Known::default()
        };
        if let Err(error) = told {
            self.fail(about, error);
        }
        let changed = self.store.change(|w| {
            if delete {
                w.delete_integration(id)
            } else {
                w.forget_sessions(id)
            }
        });
        match changed {
            // They were stopped when it began; a start since then was refused.
            Ok(_) if delete => _ = self.integrations.known.remove(&id),
            Ok(_) => {}
            Err(error) => self.fail(about, error),
        }
    }

    /// Its active sessions stop. Nothing happens when nobody was logged in.
    pub(crate) fn login_ended(&mut self, id: IntegrationId) {
        let stopped = self.active_of(id);
        let known = self.integrations.known.entry(id).or_default();
        if known.login.take().is_none() && stopped.is_empty() {
            return;
        }
        known.number += 1;
        known.told = false;
        known.extending = false;
        for session in &stopped {
            self.stop(*session);
        }
        if !stopped.is_empty() {
            self.send(Event::LoginEnded {
                integration: id,
                stopped,
            });
        }
    }

    pub(crate) fn look_at_the_logins(&mut self) {
        let ids: Vec<_> = self.integrations.known.keys().copied().collect();
        for id in ids {
            self.look_at_the_login(id);
        }
    }

    fn look_at_the_login(&mut self, id: IntegrationId) {
        let now = (self.config.now)();
        let active = self.active_of(id).len();
        let Some(known) = self.integrations.known.get_mut(&id) else {
            return;
        };
        let Some(login) = known.login else {
            return;
        };
        if login.ends_at > now + BEFORE_THE_END {
            return;
        }
        if login.extends {
            let too_early = known.not_before.is_some_and(|t| now < t);
            if active == 0 || known.extending || too_early {
                return;
            }
            let Some(integration) = self.store.workspace().integration(id).cloned() else {
                return;
            };
            known.extending = true;
            let number = known.number;
            let (sso, answer) = (self.config.sso.clone(), self.answer.clone());
            // Not stopped by a sync or a login: a refresh token may work only once.
            tokio::spawn(async move {
                let login = sso.extend(&integration).await;
                let extended = Answer::Extended(id, number, login);
                let _ = answer.send(RunnerAnswer::Integration(extended));
            });
        } else if login.ends_at <= now {
            self.login_ended(id);
        } else if active > 0 && !known.told {
            known.told = true;
            self.send(Event::LoginEnds {
                integration: id,
                ends_at: login.ends_at,
                active,
            });
        }
    }

    fn extended(&mut self, id: IntegrationId, number: u64, result: Result<Login, Error>) {
        if !self.integrations.is_login(id, number) {
            return;
        }
        if result
            .as_ref()
            .is_err_and(|e| e.kind() == Kind::NotSignedIn)
        {
            return self.login_ended(id);
        }
        let now = (self.config.now)();
        let Some(known) = self.integrations.known.get_mut(&id) else {
            return;
        };
        known.extending = false;
        if let Ok(login) = result {
            known.login = Some(login);
            if !login.extends || login.ends_at > now + BEFORE_THE_END {
                known.failures = 0;
                known.not_before = None;
                // It may be time to tell the person.
                return self.look_at_the_login(id);
            }
        }
        // AWS could not be asked.
        known.failures += 1;
        known.not_before = Some(now + pause_after(known.failures));
    }
}
