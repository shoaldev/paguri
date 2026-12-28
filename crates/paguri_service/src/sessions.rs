//! Start, renew, stop and try again.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, SystemTime};

use paguri_core::address::AddressId;
use paguri_core::aws_files::{self, Agreement, Entry, Put, Renewed};
use paguri_core::integration::IntegrationId;
use paguri_core::keys::{Keys, pause_after, pause_offline, renew_at};
use paguri_core::list::full_name;
use paguri_core::profile::ProfileName;
use paguri_core::session::{Session, SessionId, SessionKind, State};
use paguri_core::workspace::{Method, Store, Workspace};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::{Instant, MissedTickBehavior};

use crate::addresses::Addresses;
use crate::codes::Codes;
use crate::console::Console;
use crate::integrations::{self, Integrations, Task};
use crate::outage::Outage;
use crate::updates::Look;
use crate::{About, Command, Config, Error, Event, HandedOut, KeysFuture, Kind, Snapshot};

/// Timers stand still while the computer sleeps, so the clock is looked at instead.
const LOOK_AT_THE_CLOCK: Duration = Duration::from_secs(10);
/// How long a renewal that began after the keys ended, as after a sleep, may take.
const LATE_RENEWAL: Duration = Duration::from_secs(60);
/// Between two looks: more is a sleep, or somebody set the clock.
const JUMP: Duration = Duration::from_secs(60);
/// How long after waking a failure that may pass stops no session: the network needs a moment.
const AFTER_WAKING: Duration = Duration::from_secs(60);

const NOT_THERE: &str = "Paguri does not have this session any more. Start one with this profile, then \
                         try again.";

/// For a tool in a terminal, as one line.
fn not_active(session: &str) -> String {
    let session = session.replace(char::is_control, " ");
    format!("{session} is not active. Start it in Paguri, then try again.")
}

/// `error`: why there are no new keys. The window says more about it.
fn ended(error: &Error) -> String {
    let why = match error.kind() {
        Kind::NoNetwork => "Paguri cannot reach AWS. Try again when the network is back.",
        _ => "there are no new ones. Paguri says why.",
    };
    format!("The keys have ended and {why}")
}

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
    /// The web consoles that are on their way.
    pub(crate) consoles: HashMap<SessionId, Console>,
    pub(crate) integrations: Integrations,
    pub(crate) addresses: Addresses,
    pub(crate) codes: Codes,
    /// Of what is in the form.
    pub(crate) test: Option<Asked>,
    pub(crate) outage: Outage,
    pub(crate) look: Look,
    /// For want of a login or a code. Some may be deleted.
    pub(crate) stopped: HashSet<SessionId>,
    /// When the clock was looked at.
    last_look: SystemTime,
    woke_at: Option<Instant>,
    last_request: u64,
    published: Option<Snapshot>,
}

/// What only the person can give before there are keys for a session: a login, or an MFA code.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    Integration(IntegrationId),
    Address(AddressId),
    /// An IAM User with an MFA device.
    User(SessionId),
}

impl Place {
    /// For a chained session that of its assumer.
    pub(crate) fn of(workspace: &Workspace, session: &Session) -> Option<Self> {
        let assumer = workspace.assumer_of(session);
        let session = assumer.as_ref().unwrap_or(session);
        match &session.kind {
            SessionKind::SingleSignOn { integration, .. } => Some(Self::Integration(*integration)),
            SessionKind::Federated { address, .. } => Some(Self::Address(*address)),
            SessionKind::IamUser {
                mfa_device: Some(_),
            } => Some(Self::User(session.id())),
            SessionKind::IamUser { mfa_device: None } | SessionKind::IamRoleChained { .. } => None,
        }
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

impl Run {
    pub(crate) fn ends_at(&self) -> Option<SystemTime> {
        match self {
            Self::Active(active) => Some(active.keys.ends_at()),
            Self::Pending { .. } => None,
        }
    }
}

pub(crate) struct Active {
    profile: ProfileName,
    keys: Keys,
    renew_at: SystemTime,
    failures: u32,
    /// Of the last try.
    failure: Option<Error>,
    renewal: Option<Renewal>,
    /// Tools that asked after the keys ended.
    waiting: Vec<mpsc::UnboundedSender<HandedOut>>,
}

/// Keys that are on their way.
pub(crate) struct Asked {
    number: u64,
    /// Of a company: its browser ends when the keys are not wanted any more. Not so with Single
    /// Sign-On, where a refresh token may work only once.
    _task: Option<Task>,
}

impl Asked {
    pub(crate) fn number(&self) -> u64 {
        self.number
    }
}

struct Renewal {
    request: Asked,
    give_up_at: SystemTime,
}

impl Active {
    pub(crate) fn keys(&self) -> &Keys {
        &self.keys
    }

    fn new(profile: ProfileName, now: SystemTime, keys: Keys) -> Self {
        Self {
            profile,
            renew_at: renew_at(now, keys.ends_at()),
            failures: 0,
            failure: None,
            renewal: None,
            waiting: Vec::new(),
            keys,
        }
    }

    fn answer(&mut self, answer: &HandedOut) {
        for tool in self.waiting.drain(..) {
            let _ = tool.send(answer.clone());
        }
    }

    fn is_offline(&self) -> bool {
        self.failure
            .as_ref()
            .is_some_and(|e| e.kind() == Kind::NoNetwork)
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
        let last_look = (config.now)();
        let mut runner = Self {
            config,
            store,
            commands,
            answers,
            answer,
            listeners: Vec::new(),
            left,
            runs: HashMap::new(),
            consoles: HashMap::new(),
            integrations: Integrations::default(),
            addresses: Addresses::default(),
            codes: Codes::default(),
            test: None,
            outage: Outage::default(),
            look: Look::default(),
            stopped: HashSet::new(),
            last_look,
            woke_at: None,
            last_request: 0,
            published: None,
        };
        runner.read_last_update();
        runner
    }

    /// Until `Command::ShutDown`, or until nobody can send a command any more.
    pub async fn run(mut self) {
        let mut clock = tokio::time::interval(LOOK_AT_THE_CLOCK);
        clock.set_missed_tick_behavior(MissedTickBehavior::Delay);
        self.read_logins();
        let mut quits = false;
        loop {
            tokio::select! {
                command = self.commands.recv() => match command {
                    None | Some(Command::ShutDown) => break,
                    Some(Command::Quit) => {
                        quits = true;
                        break;
                    }
                    Some(command) => self.command(command),
                },
                Some(answer) = self.answers.recv() => self.answered(answer),
                _ = clock.tick() => {
                    self.look_for_a_jump();
                    self.look_at_the_clock();
                    self.look_at_the_outage();
                    self.look_at_the_logins();
                    self.look_for_a_version();
                }
            }
            self.publish();
        }
        // A second copy of Paguri gets no answer any more, and waits for the end of this one.
        self.commands.close();
        let sessions: Vec<_> = self.runs.keys().copied().collect();
        for session in sessions {
            self.stop(session);
        }
        self.publish();
        if quits {
            self.update_at_quit();
        }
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
            Command::CreateSession { draft, keys } => self.create_session(draft, keys),
            Command::EditSession {
                session,
                draft,
                keys,
            } => self.edit_session(session, draft, keys),
            Command::TestSession {
                session,
                draft,
                keys,
            } => self.test_session(session, draft, keys),
            Command::CancelTest => self.test = None,
            Command::ConfirmCode { session, code } => self.confirm_code(session, code),
            Command::CancelCode => self.cancel_code(),
            Command::EnterCode(session) => self.enter_code(session),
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
            Command::DeleteSession(id) => self.delete_session(id),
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
            Command::SetMethod(method) => self.set_method(method),
            Command::Console { session, purpose } => self.open_console(session, purpose),
            Command::SetConsoleHours(hours) => {
                self.change(|w| w.set_console_hours(hours));
            }
            Command::SaveSegment { name, filter } => {
                self.change(|w| w.save_segment(&name, filter));
            }
            Command::DeleteSegment(name) => {
                self.change(|w| {
                    w.delete_segment(&name);
                    Ok(())
                });
            }
            Command::LookForVersions(look) => self.set_look_for_versions(look),
            Command::CheckForVersions => self.check_for_versions(),
            Command::DownloadUpdate => self.download_update(),
            Command::RestartToUpdate => self.restart_to_update(),
            Command::SkipVersion => self.skip_version(),
            Command::HandOut { session, answer } => self.hand_out(session, answer),
            Command::Start { session, agreement } => self.start(session, agreement),
            Command::Stop(session) => self.stop(session),
            Command::Woke => {
                // The clock may have told already.
                if self.woke_at.is_none_or(|t| t.elapsed() > LOOK_AT_THE_CLOCK) {
                    self.woke();
                    self.look_at_the_clock();
                }
            }
            Command::Listen(listener) => {
                let _ = listener.send(Event::Changed(self.snapshot()));
                self.listeners.push(listener);
                if let Some(event) = self.look.said.take() {
                    self.send(event);
                }
                for error in std::mem::take(&mut self.left) {
                    self.fail(About::Nothing, error);
                }
            }
            Command::Show => self.send(Event::Show),
            Command::Quit | Command::ShutDown => {}
        }
    }

    fn sessions_of(&self, profile: &ProfileName) -> Vec<SessionId> {
        let sessions = self.store.workspace().sessions().iter();
        let of_profile = sessions.filter(|s| s.profile == *profile);
        of_profile.map(Session::id).collect()
    }

    pub(crate) fn change(
        &mut self,
        change: impl FnOnce(&mut Workspace) -> paguri_core::Result<()>,
    ) -> bool {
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

    pub(crate) fn restart(&mut self, sessions: Vec<SessionId>) {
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
        let place = self.place(&session);
        if self.leaves(place.as_ref()) {
            return;
        }
        // Before a login or a question that would be for nothing.
        if let Err(error) = self.command_line(id) {
            return self.fail(About::Session(id), error);
        }
        let profile = &session.profile;
        let method = self.store.workspace().method();
        let checked = aws_files::check(
            &mut self.store,
            &self.config.paths,
            profile,
            method,
            &session.region,
            agreement.as_ref(),
        );
        match checked {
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

    /// Whether the person logs out there.
    pub(crate) fn leaves(&self, place: Option<&Place>) -> bool {
        match place {
            Some(Place::Integration(id)) => self.logs_out(*id),
            Some(Place::Address(id)) => self.addresses.leaves(*id),
            Some(Place::User(_)) | None => false,
        }
    }

    /// What AWS tools run for the keys of this session. None: they find the keys in a file.
    fn command_line(&self, session: SessionId) -> Result<Option<String>, Error> {
        if self.store.workspace().method() == Method::CredentialFile {
            return Ok(None);
        }
        let program = &self.config.program;
        if !program.exists() {
            return Err(Error::ProgramGone);
        }
        Ok(Some(aws_files::command_line(program, session)?))
    }

    fn set_method(&mut self, method: Method) {
        if self.store.workspace().method() == method {
            return;
        }
        for session in self.runs.keys().copied().collect::<Vec<_>>() {
            self.stop(session);
        }
        self.change(|w| {
            w.set_method(method);
            Ok(())
        });
    }

    /// Asks AWS for nothing while the keys are valid (009, FR-006).
    fn hand_out(&mut self, number: u64, answer: mpsc::UnboundedSender<HandedOut>) {
        let now = (self.config.now)();
        let mut sessions = self.store.workspace().sessions().iter();
        let Some(session) = sessions.find(|s| s.id().number() == number) else {
            let _ = answer.send(Err(NOT_THERE.into()));
            return;
        };
        let (id, name) = (session.id(), full_name(session));
        if self.ends_at(id).is_some_and(|end| end <= now) {
            // The computer may have slept, and the next look can be ten seconds away.
            self.look_for_a_jump();
            self.look_at_the_clock();
        }
        let just_woke = self.just_woke();
        let answered = match self.runs.get_mut(&id) {
            Some(Run::Active(active)) if active.keys.ends_at() > now => Ok(active.keys.for_tools()),
            Some(Run::Active(active)) => match &active.failure {
                Some(error) if !just_woke => Err(ended(error)),
                _ => {
                    active.waiting.push(answer);
                    return;
                }
            },
            Some(Run::Pending { .. }) | None => Err(not_active(&name)),
        };
        let _ = answer.send(answered);
    }

    pub(crate) fn place(&self, session: &Session) -> Option<Place> {
        Place::of(self.store.workspace(), session)
    }

    pub(crate) fn next_request(&mut self) -> u64 {
        self.last_request += 1;
        self.last_request
    }

    pub(crate) fn ask_for_keys(&mut self, session: Session) -> Asked {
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
        self.asked(request, &task, self.place(session).as_ref())
    }

    pub(crate) fn asked(&self, number: u64, task: &JoinHandle<()>, place: Option<&Place>) -> Asked {
        let of_company = matches!(place, Some(Place::Address(_)));
        Asked {
            number,
            _task: of_company.then(|| Task::of(task)),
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
        if self.is_for_console(id, asked) {
            return self.console_keys(id, login, keys);
        }
        match self.runs.get_mut(&id) {
            Some(Run::Pending {
                request: Some(request),
                session,
                logged_in,
                ..
            }) if request.number == asked => {
                if let Some(place) = Place::of(self.store.workspace(), session)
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
        self.log_in_for(place, login);
    }

    /// `login`: the last one when the keys were asked for that nobody may have.
    pub(crate) fn log_in_for(&mut self, place: Place, login: u64) {
        match place {
            Place::Integration(integration) => {
                if self.integrations.is_login(integration, login) {
                    self.login_ended(integration);
                }
                if self.integrations.has_login(integration) {
                    self.ask_after_login(&place);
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
                        && Place::of(self.store.workspace(), session) == Some(place)
                    {
                        *request = None;
                        *logged_in = true;
                    }
                }
                let workspace = self.store.workspace();
                for console in self.consoles.values_mut() {
                    if Place::of(workspace, console.session()) == Some(place) {
                        console.wait_for_login();
                    }
                }
                self.log_in_to(address);
            }
            Place::User(user) if self.codes.number(user) == login => self.codes.ask(user),
            Place::Address(_) | Place::User(_) => self.ask_after_login(&place),
        }
    }

    /// Asks for the keys of the sessions and consoles that waited for the login.
    pub(crate) fn ask_after_login(&mut self, place: &Place) {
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
        for id in self.consoles_waiting_for(place) {
            self.go_on_with_console(id, None);
        }
    }

    pub(crate) fn waiting_for(&self, place: &Place) -> Vec<SessionId> {
        let waits = |run: &Run| {
            matches!(run, Run::Pending { request: None, session, .. }
                if self.place(session).as_ref() == Some(place))
        };
        let runs = self.runs.iter().filter(|(_, run)| waits(run));
        runs.map(|(id, _)| *id).collect()
    }

    pub(crate) fn active_of(&self, place: &Place) -> Vec<SessionId> {
        let sessions = self.store.workspace().sessions().iter();
        let of_place = sessions.filter(|s| self.place(s).as_ref() == Some(place));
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
        let place = self.place(&session);
        let (id, profile) = (session.id(), session.profile);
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
        self.network_is_back();
        if let Some(Place::Address(address)) = place {
            self.login_works(address);
        }
        let command = match self.command_line(id) {
            Ok(command) => command,
            Err(error) => return self.fail(About::Session(id), error),
        };
        let entry = match &command {
            Some(command) => Entry::Command(command),
            None => Entry::Keys(&keys),
        };
        let put = aws_files::put(
            &mut self.store,
            &self.config.paths,
            &profile,
            entry,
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
            self.forget(stopped);
            self.send(Event::StoppedByAnother {
                stopped,
                by: id,
                profile: profile.clone(),
            });
        }
        self.stopped.remove(&id);
        let active = Active::new(profile, now, keys);
        self.runs.insert(id, Run::Active(active));
    }

    fn renewed(&mut self, id: SessionId, login: u64, keys: Result<Keys, Error>) {
        let Some(Run::Active(active)) = self.runs.get_mut(&id) else {
            return;
        };
        active.renewal = None;
        let now = (self.config.now)();
        match &keys {
            Err(error) if error.kind() == Kind::NoNetwork => self.outage.found(),
            // Says nothing about the network.
            Err(Error::KeychainUnavailable | Error::NoBrowser | Error::LoginWindowOpen) => {}
            _ => self.network_is_back(),
        }
        let just_woke = self.just_woke();
        let Some(Run::Active(active)) = self.runs.get_mut(&id) else {
            return;
        };
        let workspace = self.store.workspace();
        let session = workspace.session(id);
        let place = session.and_then(|s| Place::of(workspace, s));
        if let Some(Place::Integration(integration)) = place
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
                let renewed = match workspace.method() {
                    Method::CredentialFile => {
                        aws_files::renew(&mut self.store, paths, &active.profile, &keys)
                    }
                    // Tools ask for them.
                    Method::CredentialProcess => Ok(Renewed::Written),
                };
                match renewed {
                    Ok(Renewed::Written) => {
                        active.answer(&Ok(keys.for_tools()));
                        *active = Active::new(active.profile.clone(), now, keys);
                        if let Some(Place::Address(address)) = place {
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
        active.failure = Some(failure.clone());
        if !just_woke {
            active.answer(&Err(ended(&failure)));
        }
        let offline = active.is_offline();
        let pause = if offline { pause_offline } else { pause_after };
        active.renew_at = now + pause(active.failures);
        let failures = active.failures;
        let ended = now >= active.keys.ends_at() && !offline && !just_woke;
        if let Some(Place::User(user)) = place
            && failure == Error::CodeNeeded
        {
            if self.codes.number(user) != login {
                // There is one since it was asked.
                if let Some(Run::Active(active)) = self.runs.get_mut(&id) {
                    active.renew_at = now;
                }
                return;
            }
            self.code_needed(user);
        } else if let Some(Place::Address(address)) = place
            && failure == Error::LoginNotFinished
        {
            // Once can be the network; the page is not looked at.
            if (failures > 1 || ended) && !just_woke {
                self.login_needed(address);
            }
        } else if failures == 1 && !offline {
            self.fail(About::Session(id), failure);
        }
        if ended {
            self.keys_ended(id);
        }
    }

    /// Timers stand still during a sleep, or run on, but the clock always shows it.
    fn look_for_a_jump(&mut self) {
        let now = (self.config.now)();
        let ahead = now.duration_since(self.last_look);
        match ahead {
            Ok(time) if time < LOOK_AT_THE_CLOCK + JUMP => {}
            Err(back) if back.duration() < JUMP => {}
            Ok(_) => return self.woke(),
            Err(_) => {
                self.woke();
                // By the new clock the time to renew can be hours away.
                for run in self.runs.values_mut() {
                    if let Run::Active(active) = run {
                        active.renew_at = now;
                    }
                }
            }
        }
        self.last_look = now;
    }

    /// What failed or began before says nothing about now.
    fn woke(&mut self) {
        let now = (self.config.now)();
        self.last_look = now;
        self.woke_at = Some(Instant::now());
        self.outage.woke();
        for run in self.runs.values_mut() {
            if let Run::Active(active) = run
                && (active.failures > 0 || active.renewal.is_some())
            {
                active.failures = 0;
                active.failure = None;
                active.renewal = None;
                active.renew_at = now;
            }
        }
    }

    fn just_woke(&self) -> bool {
        self.woke_at.is_some_and(|t| t.elapsed() < AFTER_WAKING)
    }

    fn look_at_the_clock(&mut self) {
        let now = (self.config.now)();
        let just_woke = self.just_woke();
        // The minute is over: whoever failed in it has one more try.
        let last_try = !just_woke
            && self
                .woke_at
                .take_if(|t| t.elapsed() >= AFTER_WAKING)
                .is_some();
        let ids: Vec<_> = self.runs.keys().copied().collect();
        for id in ids {
            let Some(Run::Active(active)) = self.runs.get(&id) else {
                continue;
            };
            let over = match &active.renewal {
                Some(renewal) => now >= renewal.give_up_at,
                // Without a failure the computer slept past the end: one try is left. Without a
                // network the session goes on, however long that takes (008, research R6).
                None => {
                    let failed = active.failures > 0 && !active.is_offline();
                    now >= active.keys.ends_at() && failed && !just_woke && !last_try
                }
            };
            if over {
                self.keys_ended(id);
            } else if active.renewal.is_none()
                && (now >= active.renew_at || last_try && active.failures > 0)
            {
                let give_up_at = active.keys.ends_at().max(now + LATE_RENEWAL);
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
        let place = session.and_then(|s| self.place(s));
        if place.as_ref().is_some_and(|p| self.wants_the_person(p)) {
            self.stopped.insert(id);
        }
        match place {
            Some(Place::Address(address)) if self.addresses.is_needed(address) => {
                self.stop(id);
                self.remember_stopped(address, id);
            }
            _ => self.stop_because(id, Error::KeysEnded),
        }
    }

    /// A login or a code is needed, so far as Paguri knows.
    fn wants_the_person(&self, place: &Place) -> bool {
        match place {
            Place::Integration(id) => !self.integrations.has_login(*id),
            Place::Address(id) => self.addresses.is_needed(*id),
            Place::User(id) => self.codes.is_needed(*id),
        }
    }

    pub(crate) fn ends_at(&self, id: SessionId) -> Option<SystemTime> {
        self.runs.get(&id)?.ends_at()
    }

    /// There is a login again.
    pub(crate) fn renew_failed_ones(&mut self, place: &Place) {
        let now = (self.config.now)();
        for id in self.active_of(place) {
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

    pub(crate) fn stop_all_of(&mut self, place: &Place) {
        self.drop_consoles_of(place);
        let sessions = self.store.workspace().sessions().iter();
        let of_place = sessions.filter(|s| self.place(s).as_ref() == Some(place));
        for session in of_place.map(Session::id).collect::<Vec<_>>() {
            self.stop(session);
        }
    }

    /// An entry that cannot be taken out now stays recorded; the next start tries again.
    pub(crate) fn stop(&mut self, id: SessionId) {
        if let Some(Run::Active(active)) = self.forget(id)
            && let Err(error) = aws_files::remove(&mut self.store, &active.profile)
        {
            self.fail(About::Session(id), error);
        }
    }

    /// Tools that wait for its keys get none.
    fn forget(&mut self, id: SessionId) -> Option<Run> {
        let mut run = self.runs.remove(&id)?;
        if let Run::Active(active) = &mut run
            && !active.waiting.is_empty()
            && let Some(session) = self.store.workspace().session(id)
        {
            active.answer(&Err(not_active(&full_name(session))));
        }
        Some(run)
    }

    pub(crate) fn fail(&mut self, about: About, error: impl Into<Error>) {
        let error = error.into();
        self.send(Event::Failed { about, error });
    }

    pub(crate) fn is_heard(&self) -> bool {
        !self.listeners.is_empty()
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
        let stopped = sessions.clone().filter(|s| self.stopped.contains(&s.id()));
        let mut concerned = sessions
            .clone()
            .filter(|s| self.stopped.contains(&s.id()) || state(s) == State::Active);
        Snapshot {
            needs_login: concerned.any(|s| {
                let place = self.place(s);
                place.is_some_and(|p| self.wants_the_person(&p))
            }),
            stopped: stopped.map(Session::id).collect(),
            addresses: self.address_links(),
            window: self.integrations.window(),
            integrations: self.links(),
            login: self.integrations.waiting(),
            code: self.codes.asked(),
            sessions: sessions.map(|s| (s.clone(), state(s))).collect(),
            profiles: workspace.profiles().to_vec(),
            default_region: workspace.default_region().into(),
            method: workspace.method(),
            console_hours: workspace.console_hours(),
            segments: workspace.segments().to_vec(),
            looks_for_versions: workspace.looks_for_versions(),
            versions: Box::new(self.versions()),
            opening: {
                let mut opening: Vec<_> = self.consoles.keys().copied().collect();
                opening.sort_unstable();
                opening
            },
        }
    }

    fn publish(&mut self) {
        self.drop_lost_consoles();
        let now = self.snapshot();
        if self.published.as_ref() != Some(&now) {
            self.send(Event::Changed(now.clone()));
            self.published = Some(now);
        }
    }
}
