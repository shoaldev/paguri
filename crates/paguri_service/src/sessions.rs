//! Start, renew, stop and try again.

use std::collections::HashMap;
use std::time::{Duration, SystemTime};

use paguri_core::aws_files::{self, Agreement, Put, Renewed};
use paguri_core::keys::{Keys, pause_after, renew_at};
use paguri_core::profile::ProfileName;
use paguri_core::session::{Session, SessionId, State};
use paguri_core::workspace::{Store, Workspace};
use tokio::sync::mpsc;
use tokio::time::MissedTickBehavior;

use crate::{Command, Config, Error, Event, Snapshot};

/// Timers stand still while the computer sleeps, so the clock is looked at instead.
const LOOK_AT_THE_CLOCK: Duration = Duration::from_secs(10);
/// How long a renewal that began after the keys ended, as after a sleep, may take.
const LATE_RENEWAL: Duration = Duration::from_secs(60);

pub struct Runner {
    config: Config,
    store: Store,
    commands: mpsc::UnboundedReceiver<Command>,
    answers: mpsc::UnboundedReceiver<Answer>,
    answer: mpsc::UnboundedSender<Answer>,
    listeners: Vec<mpsc::UnboundedSender<Event>>,
    /// What could not be cleaned up, until somebody listens.
    left: Vec<paguri_core::Error>,
    /// Every session that is not here is inactive.
    runs: HashMap<SessionId, Run>,
    last_request: u64,
    published: Option<Snapshot>,
}

struct Answer {
    session: SessionId,
    request: u64,
    keys: Result<Keys, Error>,
}

enum Run {
    Pending {
        request: u64,
        /// As it was when the start began.
        session: Session,
        agreement: Option<Agreement>,
    },
    Active(Active),
}

struct Active {
    profile: ProfileName,
    ends_at: SystemTime,
    renew_at: SystemTime,
    failures: u32,
    renewal: Option<Renewal>,
}

struct Renewal {
    request: u64,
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
            last_request: 0,
            published: None,
        }
    }

    /// Until `Command::ShutDown`, or until nobody can send a command any more.
    pub async fn run(mut self) {
        let mut clock = tokio::time::interval(LOOK_AT_THE_CLOCK);
        clock.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                command = self.commands.recv() => match command {
                    None | Some(Command::ShutDown) => break,
                    Some(command) => self.command(command),
                },
                Some(answer) = self.answers.recv() => self.answered(answer),
                _ = clock.tick() => self.look_at_the_clock(),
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
            } => {
                self.change(|w| w.add_integration(alias, &start_url, region).map(drop));
            }
            Command::AddSession {
                alias,
                kind,
                profile,
                region,
            } => {
                self.change(|w| w.add_session(alias, kind, profile, region).map(drop));
            }
            Command::ChangeSession(new) => {
                let id = new.id();
                let old = self.store.workspace().session(id);
                let moved = old.is_some_and(|o| o.profile != new.profile || o.region != new.region);
                let restart = if moved { vec![id] } else { Vec::new() };
                self.change_and_restart(restart, |w| w.change_session(new));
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
            Command::Start { session, agreement } => self.start(session, agreement),
            Command::Stop(session) => self.stop(session),
            Command::Listen(listener) => {
                let _ = listener.send(Event::Changed(self.snapshot()));
                self.listeners.push(listener);
                for error in std::mem::take(&mut self.left) {
                    self.fail(None, error);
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
        result.map_err(|e| self.fail(None, e)).is_ok()
    }

    /// Those of the sessions that run stop and start again with their new profile or region. A
    /// change that fails stops nothing.
    fn change_and_restart(
        &mut self,
        sessions: Vec<SessionId>,
        change: impl FnOnce(&mut Workspace) -> paguri_core::Result<()>,
    ) {
        if !self.change(change) {
            return;
        }
        let running = sessions.into_iter().filter(|s| self.runs.contains_key(s));
        for session in running.collect::<Vec<_>>() {
            self.stop(session);
            self.start(session, None);
        }
    }

    fn start(&mut self, id: SessionId, agreement: Option<Agreement>) {
        if self.runs.contains_key(&id) {
            return;
        }
        let Some(session) = self.store.workspace().session(id).cloned() else {
            let error = paguri_core::Error::WrongInput("There is no such session");
            return self.fail(Some(id), error);
        };
        let profile = &session.profile;
        let paths = &self.config.paths;
        match aws_files::check(&mut self.store, paths, profile, agreement.as_ref()) {
            Err(error) => return self.fail(Some(id), error),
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
        let request = self.ask_for_keys(session.clone());
        let run = Run::Pending {
            request,
            session,
            agreement,
        };
        self.runs.insert(id, run);
    }

    fn ask_for_keys(&mut self, session: Session) -> u64 {
        self.last_request += 1;
        let request = self.last_request;
        let answer = self.answer.clone();
        let id = session.id();
        let keys = (self.config.source)(self.store.workspace(), session);
        tokio::spawn(async move {
            let keys = keys.await;
            let _ = answer.send(Answer {
                session: id,
                request,
                keys,
            });
        });
        request
    }

    fn answered(&mut self, answer: Answer) {
        let id = answer.session;
        match self.runs.get(&id) {
            Some(Run::Pending { request, .. }) if *request == answer.request => {
                if let Some(Run::Pending {
                    session, agreement, ..
                }) = self.runs.remove(&id)
                {
                    self.started(session, agreement, answer.keys);
                }
            }
            Some(Run::Active(Active {
                renewal: Some(renewal),
                ..
            })) if renewal.request == answer.request => self.renewed(id, answer.keys),
            // Of a start or a renewal that is over.
            _ => {}
        }
    }

    fn started(
        &mut self,
        session: Session,
        agreement: Option<Agreement>,
        keys: Result<Keys, Error>,
    ) {
        let (id, profile) = (session.id(), session.profile);
        let now = (self.config.now)();
        let keys = match keys {
            Ok(keys) if keys.ends_at() <= now => return self.fail(Some(id), Error::KeysEnded),
            Ok(keys) => keys,
            Err(error) => return self.fail(Some(id), error),
        };
        let put = aws_files::put(
            &mut self.store,
            &self.config.paths,
            &profile,
            &keys,
            &session.region,
            agreement.as_ref(),
        );
        match put {
            Err(error) => return self.fail(Some(id), error),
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

    fn renewed(&mut self, id: SessionId, keys: Result<Keys, Error>) {
        let Some(Run::Active(active)) = self.runs.get_mut(&id) else {
            return;
        };
        active.renewal = None;
        let now = (self.config.now)();
        let failure: Error = match keys {
            Ok(keys) => {
                let paths = &self.config.paths;
                match aws_files::renew(&mut self.store, paths, &active.profile, &keys) {
                    Ok(Renewed::Written) => {
                        *active = Active::new(active.profile.clone(), now, &keys);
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
            Err(error) if !error.may_pass() => return self.stop_because(id, error),
            Err(error) => error,
        };
        active.failures += 1;
        active.renew_at = now + pause_after(active.failures);
        let (first, ended) = (active.failures == 1, now >= active.ends_at);
        if first {
            self.fail(Some(id), failure);
        }
        if ended {
            self.stop_because(id, Error::KeysEnded);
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
                self.stop_because(id, Error::KeysEnded);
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

    fn stop_because(&mut self, id: SessionId, error: impl Into<Error>) {
        self.stop(id);
        self.fail(Some(id), error);
    }

    /// An entry that cannot be taken out now stays recorded; the next start tries again.
    fn stop(&mut self, id: SessionId) {
        if let Some(Run::Active(active)) = self.runs.remove(&id)
            && let Err(error) = aws_files::remove(&mut self.store, &active.profile)
        {
            self.fail(Some(id), error);
        }
    }

    fn fail(&mut self, session: Option<SessionId>, error: impl Into<Error>) {
        let error = error.into();
        self.send(Event::Failed { session, error });
    }

    fn send(&mut self, event: Event) {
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
            integrations: workspace.integrations().to_vec(),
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
