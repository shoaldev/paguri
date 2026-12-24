//! Start, renew, stop and try again.

use std::collections::HashMap;
use std::time::{Duration, SystemTime};

use paguri_core::address::AddressId;
use paguri_core::aws_files::{self, Agreement, Put, Renewed};
use paguri_core::integration::IntegrationId;
use paguri_core::keys::{Keys, pause_after, renew_at};
use paguri_core::profile::ProfileName;
use paguri_core::session::{Session, SessionId, State};
use paguri_core::workspace::{Store, Workspace};
use tokio::sync::mpsc;
use tokio::time::MissedTickBehavior;

use crate::addresses::Addresses;
use crate::integrations::{self, Integrations, Task};
use crate::{About, Command, Config, Error, Event, KeysFuture, Kind, Snapshot};

/// Timers stand still while the computer sleeps, so the clock is looked at instead.
const LOOK_AT_THE_CLOCK: Duration = Duration::from_secs(10);
/// How long a renewal that began after the keys ended, as after a sleep, may take.
const LATE_RENEWAL: Duration = Duration::from_secs(60);

pub struct Runner {
    pub(crate) config: Config,
    pub(crate) store: Store,
    commands: mpsc::UnboundedReceiver<Command>,
    answers: mpsc::UnboundedReceiver<Answer>,
    pub(crate) answer: mpsc::UnboundedSender<Answer>,
    listeners: Vec<mpsc::UnboundedSender<Event>>,
    /// What could not be cleaned up, until somebody listens.
    left: Vec<paguri_core::Error>,
    /// Every session that is not here is inactive.
    pub(crate) runs: HashMap<SessionId, Run>,
    pub(crate) integrations: Integrations,
    pub(crate) addresses: Addresses,
    last_request: u64,
    published: Option<Snapshot>,
}

/// Where the person logs in for a session.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Integration(IntegrationId),
    Address(AddressId),
}

impl Place {
    pub(crate) fn of(session: &Session) -> Option<Self> {
        let integration = session.integration().map(Self::Integration);
        integration.or(session.address().map(Self::Address))
    }
}

pub(crate) enum Answer {
    Keys {
        session: SessionId,
        request: u64,
        /// Which login of its place was the last one when they were asked for.
        login: u64,
        keys: Result<Keys, Error>,
    },
    Integration(integrations::Answer),
}

pub(crate) enum Run {
    Pending {
        /// None while it waits for a login.
        request: Option<Asked>,
        /// As it was when the start began.
        session: Session,
        agreement: Option<Agreement>,
        /// Already waited for a login: a second refusal ends the start (005, research R7).
        logged_in: bool,
    },
    Active(Active),
}

pub(crate) struct Active {
    profile: ProfileName,
    ends_at: SystemTime,
    renew_at: SystemTime,
    failures: u32,
    renewal: Option<Renewal>,
}

/// Keys that are on their way.
pub(crate) struct Asked {
    number: u64,
    /// Of a company: its browser ends when the keys are not wanted any more. Not so with Single
    /// Sign-On, where a refresh token may work only once.
    _task: Option<Task>,
}

struct Renewal {
    request: Asked,
    give_up_at: SystemTime,
}

impl Active {
    fn new(profile: ProfileName, now: SystemTime, keys: &Keys) -> Self {
        Self {
            profile,
            ends_at: keys.ends_at(),
            renew_at: renew_at(now, keys.ends_at()),
            failures: 0,
            renewal: None,
        }
    }
}

impl Runner {
    pub(crate) fn new(
        config: Config,
        store: Store,
        commands: mpsc::UnboundedReceiver<Command>,
        left: Vec<paguri_core::Error>,
    ) -> Self {
        let (answer, answers) = mpsc::unbounded_channel();
        Self {
            config,
            store,
            commands,
            answers,
            answer,
            listeners: Vec::new(),
            left,
            runs: HashMap::new(),
            integrations: Integrations::default(),
            addresses: Addresses::default(),
            last_request: 0,
            published: None,
        }
    }

    /// Until `Command::ShutDown`, or until nobody can send a command any more.
    pub async fn run(mut self) {
        let mut clock = tokio::time::interval(LOOK_AT_THE_CLOCK);
        clock.set_missed_tick_behavior(MissedTickBehavior::Delay);
        self.read_logins();
        loop {
            tokio::select! {
                command = self.commands.recv() => match command {
                    None | Some(Command::ShutDown) => break,
                    Some(command) => self.command(command),
                },
                Some(answer) = self.answers.recv() => self.answered(answer),
                _ = clock.tick() => {
                    self.look_at_the_clock();
                    self.look_at_the_logins();
                }
            }
            self.publish();
        }
        let sessions: Vec<_> = self.runs.keys().copied().collect();
        for session in sessions {
            self.stop(session);
        }
        self.publish();
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::AddIntegration {
                alias,
                start_url,
                region,
            } => self.add_integration(alias, start_url, region),
            Command::RenameIntegration { integration, alias } => {
                self.change(|w| w.rename_integration(integration, alias));
            }
            Command::Sync(id) => self.sync(id),
            Command::LogIn(id) => self.log_in(id),
            Command::CancelLogIn => self.cancel_log_in(),
            Command::LogOut(id) => self.log_out(id, false),
            Command::DeleteIntegration(id) => self.log_out(id, true),
            Command::AddSession {
                alias,
                kind,
                profile,
                region,
            } => {
                self.change(|w| w.add_session(alias, kind, profile, region).map(drop));
            }
            Command::AddFederated(new) => {
                if let Err(error) = self.store.change(|w| w.add_federated(new)) {
                    self.fail(About::SessionForm, error);
                }
            }
            Command::EditFederated { session: id, new } => {
                let old = self.store.workspace().session(id).cloned();
                if let Err(error) = self.store.change(|w| w.edit_federated(id, new)) {
                    return self.fail(About::SessionForm, error);
                }
                let new = self.store.workspace().session(id);
                let moved = old.zip(new).is_some_and(|(old, new)| {
                    old.profile != new.profile || old.region != new.region || old.kind != new.kind
                });
                if moved {
                    self.restart(vec![id]);
                }
            }
            Command::UseRole { session, role } => self.use_role(session, role),
            Command::AddAddress(url) => {
                self.change(|w| w.add_address(&url).map(drop));
            }
            Command::EditAddress { address, url } => self.edit_address(address, url),
            Command::DeleteAddress(id) => self.delete_address(id),
            Command::LogOutOfAddress(id) => self.log_out_of(id),
            Command::LogInToAddress(id) => self.log_in_again(id),
            Command::ContinueLogIn => self.continue_login(true),
            Command::ShowLogInWindow => self.show_window(),
            Command::ChangeSession(new) => {
                let id = new.id();
                let old = self.store.workspace().session(id);
                let moved = old.is_some_and(|o| o.profile != new.profile || o.region != new.region);
                let restart = if moved { vec![id] } else { Vec::new() };
                self.change_and_restart(restart, |w| w.change_session(new));
            }
            Command::UseProfile { session, profile } => {
                let old = self.store.workspace().session(session);
                if old.is_some_and(|o| o.profile == profile) {
                    return;
                }
                self.change_and_restart(vec![session], |w| w.use_profile(session, profile));
            }
            Command::DeleteSession(id) => {
                self.stop(id);
                self.change(|w| w.delete_session(id));
            }
            Command::AddProfile(name) => _ = self.change(|w| w.add_profile(name)),
            Command::RenameProfile { from, to } => {
                let sessions = self.sessions_of(&from);
                self.change_and_restart(sessions, |w| w.rename_profile(&from, to));
            }
            Command::DeleteProfile(name) => {
                let sessions = self.sessions_of(&name);
                self.change_and_restart(sessions, |w| w.delete_profile(&name));
            }
            Command::SetDefaultRegion(region) => {
                self.change(|w| w.set_default_region(region));
            }
            Command::Start { session, agreement } => self.start(session, agreement),
            Command::Stop(session) => self.stop(session),
            Command::Listen(listener) => {
                let _ = listener.send(Event::Changed(self.snapshot()));
                self.listeners.push(listener);
                for error in std::mem::take(&mut self.left) {
                    self.fail(About::Nothing, error);
                }
            }
            Command::ShutDown => {}
        }
    }

    fn sessions_of(&self, profile: &ProfileName) -> Vec<SessionId> {
        let sessions = self.store.workspace().sessions().iter();
        let of_profile = sessions.filter(|s| s.profile == *profile);
        of_profile.map(Session::id).collect()
    }

    fn change(&mut self, change: impl FnOnce(&mut Workspace) -> paguri_core::Result<()>) -> bool {
        let result = self.store.change(change);
        result.map_err(|e| self.fail(About::Nothing, e)).is_ok()
    }

    /// Those of the sessions that run stop and start again with their new profile or region. A
    /// change that fails stops nothing.
    pub(crate) fn change_and_restart(
        &mut self,
        sessions: Vec<SessionId>,
        change: impl FnOnce(&mut Workspace) -> paguri_core::Result<()>,
    ) {
        if self.change(change) {
            self.restart(sessions);
        }
    }

    fn restart(&mut self, sessions: Vec<SessionId>) {
        let running = sessions.into_iter().filter(|s| self.runs.contains_key(s));
        for session in running.collect::<Vec<_>>() {
            self.stop(session);
            self.start(session, None);
        }
    }

    pub(crate) fn start(&mut self, id: SessionId, agreement: Option<Agreement>) {
        if self.runs.contains_key(&id) {
            return;
        }
        let Some(session) = self.store.workspace().session(id).cloned() else {
            let error = paguri_core::Error::WrongInput("There is no such session");
            return self.fail(About::Session(id), error);
        };
        let place = Place::of(&session);
        let leaves = match place {
            Some(Place::Integration(id)) => self.logs_out(id),
            Some(Place::Address(id)) => self.addresses.leaves(id),
            None => false,
        };
        if leaves {
            return;
        }
        let profile = &session.profile;
        let paths = &self.config.paths;
        match aws_files::check(&mut self.store, paths, profile, agreement.as_ref()) {
            Err(error) => return self.fail(About::Session(id), error),
            Ok(Some(question)) => {
                return self.send(Event::AskToReplace {
                    session: id,
                    profile: profile.clone(),
                    question,
                });
            }
            Ok(None) => {}
        }
        // The later of two starts wins. An active session stays until the keys are here.
        self.runs.retain(
            |_, run| !matches!(run, Run::Pending { session, .. } if session.profile == *profile),
        );
        // Without a login of a company there is nothing to try without a window.
        let window = match place {
            Some(Place::Address(address)) if !self.is_logged_in(address) => Some(address),
            _ => None,
        };
        let request = match window {
            Some(_) => None,
            None => Some(self.ask_for_keys(session.clone())),
        };
        let run = Run::Pending {
            request,
            session,
            agreement,
            logged_in: window.is_some(),
        };
        self.runs.insert(id, run);
        if let Some(address) = window {
            self.log_in_to(address);
        }
    }

    pub(crate) fn next_request(&mut self) -> u64 {
        self.last_request += 1;
        self.last_request
    }

    fn ask_for_keys(&mut self, session: Session) -> Asked {
        let keys = (self.config.source)(self.store.workspace(), session.clone());
        self.wait_for_keys(&session, keys)
    }

    pub(crate) fn wait_for_keys(&mut self, session: &Session, keys: KeysFuture) -> Asked {
        let request = self.next_request();
        let login = self.login_number(session);
        let answer = self.answer.clone();
        let id = session.id();
        let task = tokio::spawn(async move {
            let keys = keys.await;
            let _ = answer.send(Answer::Keys {
                session: id,
                request,
                login,
                keys,
            });
        });
        let of_company = session.address().is_some();
        Asked {
            number: request,
            _task: of_company.then(|| Task::of(&task)),
        }
    }

    fn answered(&mut self, answer: Answer) {
        let (id, asked, login, keys) = match answer {
            Answer::Integration(answer) => return self.integration_answered(answer),
            Answer::Keys {
                session,
                request,
                login,
                keys,
            } => (session, request, login, keys),
        };
        match self.runs.get_mut(&id) {
            Some(Run::Pending {
                request: Some(request),
                session,
                logged_in,
                ..
            }) if request.number == asked => {
                if let Some(place) = Place::of(session)
                    && !*logged_in
                    && keys.as_ref().is_err_and(|e| e.kind() == Kind::NotSignedIn)
                {
                    return self.start_after_login(id, place, login);
                }
                if let Some(Run::Pending {
                    session, agreement, ..
                }) = self.runs.remove(&id)
                {
                    self.started(session, agreement, keys);
                }
            }
            Some(Run::Active(Active {
                renewal: Some(renewal),
                ..
            })) if renewal.request.number == asked => self.renewed(id, login, keys),
            // Of a start or a renewal that is over.
            _ => {}
        }
    }

    /// Nobody is logged in: the session waits for a login, unless there was one meanwhile.
    fn start_after_login(&mut self, id: SessionId, place: Place, login: u64) {
        if let Some(Run::Pending {
            request, logged_in, ..
        }) = self.runs.get_mut(&id)
        {
            *request = None;
            *logged_in = true;
        }
        match place {
            Place::Integration(integration) => {
                if self.integrations.is_login(integration, login) {
                    self.login_ended(integration);
                }
                if self.integrations.has_login(integration) {
                    self.ask_after_login(place);
                } else {
                    self.log_in_for_start(integration);
                }
            }
            Place::Address(address) if self.addresses.number(address) == login => {
                self.note_login(address, false);
                // The others need not find out for themselves, with the browser of the window.
                for run in self.runs.values_mut() {
                    if let Run::Pending {
                        request,
                        session,
                        logged_in,
                        ..
                    } = run
                        && Place::of(session) == Some(place)
                    {
                        *request = None;
                        *logged_in = true;
                    }
                }
                self.log_in_to(address);
            }
            Place::Address(_) => self.ask_after_login(place),
        }
    }

    /// Asks for the keys of the sessions that waited for the login.
    pub(crate) fn ask_after_login(&mut self, place: Place) {
        for id in self.waiting_for(place) {
            let Some(Run::Pending { session, .. }) = self.runs.get(&id) else {
                continue;
            };
            let session = session.clone();
            let asked = self.ask_for_keys(session);
            if let Some(Run::Pending { request, .. }) = self.runs.get_mut(&id) {
                *request = Some(asked);
            }
        }
    }

    pub(crate) fn waiting_for(&self, place: Place) -> Vec<SessionId> {
        let waits = |run: &Run| {
            matches!(run, Run::Pending { request: None, session, .. }
                if Place::of(session) == Some(place))
        };
        let runs = self.runs.iter().filter(|(_, run)| waits(run));
        runs.map(|(id, _)| *id).collect()
    }

    pub(crate) fn active_of(&self, place: Place) -> Vec<SessionId> {
        let sessions = self.store.workspace().sessions().iter();
        let of_place = sessions.filter(|s| Place::of(s) == Some(place));
        let ids = of_place.map(Session::id);
        ids.filter(|id| matches!(self.runs.get(id), Some(Run::Active(_))))
            .collect()
    }

    fn started(
        &mut self,
        session: Session,
        agreement: Option<Agreement>,
        keys: Result<Keys, Error>,
    ) {
        let (id, address, profile) = (session.id(), session.address(), session.profile);
        let now = (self.config.now)();
        let keys = match keys {
            Ok(keys) if keys.ends_at() <= now => {
                return self.fail(About::Session(id), Error::KeysEnded);
            }
            Ok(keys) => keys,
            Err(Error::OtherRoles(roles)) => {
                return self.send(Event::ChooseRole { session: id, roles });
            }
            Err(error) => return self.fail(About::Session(id), error),
        };
        if let Some(address) = address {
            self.login_works(address);
        }
        let put = aws_files::put(
            &mut self.store,
            &self.config.paths,
            &profile,
            &keys,
            &session.region,
            agreement.as_ref(),
        );
        match put {
            Err(error) => return self.fail(About::Session(id), error),
            Ok(Put::Ask(question)) => {
                return self.send(Event::AskToReplace {
                    session: id,
                    profile,
                    question,
                });
            }
            Ok(Put::Written) => {}
        }
        // Its entry is replaced already.
        let other = self.runs.iter().find_map(|(other, run)| match run {
            Run::Active(active) if active.profile == profile => Some(*other),
            _ => None,
        });
        if let Some(stopped) = other {
            self.runs.remove(&stopped);
            self.send(Event::StoppedByAnother {
                stopped,
                by: id,
                profile: profile.clone(),
            });
        }
        let active = Active::new(profile, now, &keys);
        self.runs.insert(id, Run::Active(active));
    }

    fn renewed(&mut self, id: SessionId, login: u64, keys: Result<Keys, Error>) {
        let Some(Run::Active(active)) = self.runs.get_mut(&id) else {
            return;
        };
        active.renewal = None;
        let now = (self.config.now)();
        let session = self.store.workspace().session(id);
        let address = session.and_then(Session::address);
        if let Some(integration) = session.and_then(Session::integration)
            && keys.as_ref().is_err_and(|e| e.kind() == Kind::NotSignedIn)
        {
            if self.integrations.is_login(integration, login) {
                return self.login_ended(integration);
            }
            // Of an older login: the new one is asked at once.
            active.renew_at = now;
            return;
        }
        let failure: Error = match keys {
            Ok(keys) => {
                let paths = &self.config.paths;
                match aws_files::renew(&mut self.store, paths, &active.profile, &keys) {
                    Ok(Renewed::Written) => {
                        *active = Active::new(active.profile.clone(), now, &keys);
                        if let Some(address) = address {
                            self.login_works(address);
                        }
                        return;
                    }
                    Ok(Renewed::Changed) => {
                        let error = Error::EntryChanged(active.profile.clone());
                        return self.stop_because(id, error);
                    }
                    // The file may be free again in a moment.
                    Err(error) => error.into(),
                }
            }
            Err(Error::OtherRoles(roles)) => {
                self.stop(id);
                return self.send(Event::ChooseRole { session: id, roles });
            }
            Err(error) if !error.may_pass() => return self.stop_because(id, error),
            Err(error) => error,
        };
        active.failures += 1;
        active.renew_at = now + pause_after(active.failures);
        let (failures, ended) = (active.failures, now >= active.ends_at);
        if let Some(address) = address
            && failure == Error::LoginNotFinished
        {
            // Once can be the network; the page is not looked at.
            if failures > 1 || ended {
                self.login_needed(address);
            }
        } else if failures == 1 {
            self.fail(About::Session(id), failure);
        }
        if ended {
            self.keys_ended(id);
        }
    }

    fn look_at_the_clock(&mut self) {
        let now = (self.config.now)();
        let ids: Vec<_> = self.runs.keys().copied().collect();
        for id in ids {
            let Some(Run::Active(active)) = self.runs.get(&id) else {
                continue;
            };
            let over = match &active.renewal {
                Some(renewal) => now >= renewal.give_up_at,
                // Without a failure the computer slept past the end: one try is left.
                None => now >= active.ends_at && active.failures > 0,
            };
            if over {
                self.keys_ended(id);
            } else if active.renewal.is_none() && now >= active.renew_at {
                let give_up_at = active.ends_at.max(now + LATE_RENEWAL);
                self.renew(id, give_up_at);
            }
        }
    }

    fn renew(&mut self, id: SessionId, give_up_at: SystemTime) {
        let Some(session) = self.store.workspace().session(id).cloned() else {
            return;
        };
        let request = self.ask_for_keys(session);
        if let Some(Run::Active(active)) = self.runs.get_mut(&id) {
            active.renewal = Some(Renewal {
                request,
                give_up_at,
            });
        }
    }

    /// Not said of a session for which the person was asked to log in.
    fn keys_ended(&mut self, id: SessionId) {
        let session = self.store.workspace().session(id);
        match session.and_then(Session::address) {
            Some(address) if self.addresses.is_needed(address) => {
                self.stop(id);
                self.remember_stopped(address, id);
            }
            _ => self.stop_because(id, Error::KeysEnded),
        }
    }

    pub(crate) fn ends_at(&self, id: SessionId) -> Option<SystemTime> {
        match self.runs.get(&id)? {
            Run::Active(active) => Some(active.ends_at),
            Run::Pending { .. } => None,
        }
    }

    /// There is a login again.
    pub(crate) fn renew_failed_ones(&mut self, address: AddressId) {
        let now = (self.config.now)();
        for id in self.active_of(Place::Address(address)) {
            if let Some(Run::Active(active)) = self.runs.get_mut(&id)
                && active.failures > 0
            {
                active.renew_at = now;
            }
        }
        self.look_at_the_clock();
    }

    fn stop_because(&mut self, id: SessionId, error: impl Into<Error>) {
        self.stop(id);
        self.fail(About::Session(id), error);
    }

    /// An entry that cannot be taken out now stays recorded; the next start tries again.
    pub(crate) fn stop(&mut self, id: SessionId) {
        if let Some(Run::Active(active)) = self.runs.remove(&id)
            && let Err(error) = aws_files::remove(&mut self.store, &active.profile)
        {
            self.fail(About::Session(id), error);
        }
    }

    pub(crate) fn fail(&mut self, about: About, error: impl Into<Error>) {
        let error = error.into();
        self.send(Event::Failed { about, error });
    }

    pub(crate) fn send(&mut self, event: Event) {
        self.listeners.retain(|l| l.send(event.clone()).is_ok());
    }

    fn snapshot(&self) -> Snapshot {
        let workspace = self.store.workspace();
        let state = |session: &Session| match self.runs.get(&session.id()) {
            None => State::Inactive,
            Some(Run::Pending { .. }) => State::Pending,
            Some(Run::Active(_)) => State::Active,
        };
        let sessions = workspace.sessions().iter();
        Snapshot {
            addresses: self.address_links(),
            window: self.integrations.window(),
            integrations: self.links(),
            login: self.integrations.waiting(),
            sessions: sessions.map(|s| (s.clone(), state(s))).collect(),
            profiles: workspace.profiles().to_vec(),
            default_region: workspace.default_region().into(),
        }
    }

    fn publish(&mut self) {
        let now = self.snapshot();
        if self.published.as_ref() != Some(&now) {
            self.send(Event::Changed(now.clone()));
            self.published = Some(now);
        }
    }
}
