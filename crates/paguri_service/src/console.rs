//! The web console as the role of a session, which stays as it is (010, contracts/service.md).

use std::time::Duration;

use paguri_core::keys::Keys;
use paguri_core::session::{Session, SessionId};
use secrecy::{ExposeSecret, SecretString};

use crate::integrations::{Answer, Task};
use crate::sessions::{Asked, Place, Run, Runner};
use crate::{About, Error, Event, KeysFuture, Kind};

/// Keys of an active session that end sooner are not used: the console may last only as long.
const LONG_ENOUGH: Duration = Duration::from_secs(30 * 60);

/// What the address is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Open,
    Copy,
}

/// As good as a password for 15 minutes. Not printed by `Debug`.
#[derive(Debug, Clone)]
pub struct ConsoleAddress(SecretString);

impl ConsoleAddress {
    /// To open or copy it at once, never to keep it.
    pub fn expose(&self) -> &str {
        self.0.expose_secret()
    }
}

impl PartialEq for ConsoleAddress {
    fn eq(&self, other: &Self) -> bool {
        self.expose() == other.expose()
    }
}

impl Eq for ConsoleAddress {}

/// One that is on its way.
pub(crate) struct Console {
    /// As it was when the person asked.
    session: Session,
    purpose: Purpose,
    step: Step,
    /// Already waited for a login: a second refusal is the end.
    logged_in: bool,
}

enum Step {
    /// For a login or a code.
    Waits,
    Keys(Asked),
    Address(
        u64,
        #[expect(dead_code, reason = "ends with the console")] Task,
    ),
}

impl Console {
    fn waits_for(&self, runner: &Runner, place: &Place) -> bool {
        matches!(self.step, Step::Waits) && runner.place(&self.session).as_ref() == Some(place)
    }

    pub(crate) fn wait_for_login(&mut self) {
        self.step = Step::Waits;
        self.logged_in = true;
    }

    pub(crate) fn session(&self) -> &Session {
        &self.session
    }
}

impl Runner {
    pub(crate) fn open_console(&mut self, id: SessionId, purpose: Purpose) {
        if let Some(console) = self.consoles.get_mut(&id) {
            console.purpose = purpose;
            return;
        }
        let Some(session) = self.store.workspace().session(id).cloned() else {
            return;
        };
        if !session.has_console() {
            let error = "The web console opens only for a role";
            return self.fail(About::Console(id), paguri_core::Error::WrongInput(error));
        }
        let place = self.place(&session);
        if self.leaves(place.as_ref()) {
            return;
        }
        let soon = (self.config.now)() + LONG_ENOUGH;
        let keys = match self.runs.get(&id) {
            Some(Run::Active(active)) if active.keys().ends_at() >= soon => {
                Some(active.keys().clone())
            }
            _ => None,
        };
        // Without a login of a company there is nothing to try without a window.
        let window = match place {
            Some(Place::Address(address)) if keys.is_none() && !self.is_logged_in(address) => {
                Some(address)
            }
            _ => None,
        };
        let step = match (keys, window) {
            (Some(keys), _) => self.ask_for_address(&session, keys),
            (None, None) => Step::Keys(self.ask_for_keys(session.clone())),
            (None, Some(_)) => Step::Waits,
        };
        let console = Console {
            session,
            purpose,
            step,
            logged_in: window.is_some(),
        };
        self.consoles.insert(id, console);
        if let Some(address) = window {
            self.log_in_to(address);
        }
    }

    fn ask_for_address(&mut self, session: &Session, keys: Keys) -> Step {
        let request = self.next_request();
        let hours = self.store.workspace().console_hours();
        // AWS refuses a length for keys that a role got (research R2).
        let hours = session.assumer().is_none().then_some(hours);
        let (id, region) = (session.id(), session.region.clone());
        let iam = self.config.iam.clone();
        let task = self.spawn(async move {
            Answer::Console(id, request, iam.console(&keys, &region, hours).await)
        });
        Step::Address(request, task)
    }

    /// Whether the keys were asked for here. `login`: as in `Answer::Keys`.
    pub(crate) fn is_for_console(&self, id: SessionId, request: u64) -> bool {
        let console = self.consoles.get(&id);
        console.is_some_and(|c| matches!(&c.step, Step::Keys(asked) if asked.number() == request))
    }

    pub(crate) fn console_keys(&mut self, id: SessionId, login: u64, keys: Result<Keys, Error>) {
        let Some(mut console) = self.consoles.remove(&id) else {
            return;
        };
        let place = self.place(&console.session);
        match keys {
            Err(error) if error.kind() == Kind::NotSignedIn && !console.logged_in => {
                let Some(place) = place else {
                    return self.fail(About::Console(id), error);
                };
                console.wait_for_login();
                self.consoles.insert(id, console);
                self.log_in_for(place, login);
            }
            Err(error) => self.fail(About::Console(id), error),
            Ok(keys) => {
                if let Some(Place::Address(address)) = place {
                    self.login_works(address);
                }
                console.step = self.ask_for_address(&console.session, keys);
                self.consoles.insert(id, console);
            }
        }
    }

    pub(crate) fn console_came(
        &mut self,
        id: SessionId,
        request: u64,
        address: Result<SecretString, Error>,
    ) {
        let is_it = |c: &Console| matches!(c.step, Step::Address(number, _) if number == request);
        if !self.consoles.get(&id).is_some_and(is_it) {
            return;
        }
        let Some(console) = self.consoles.remove(&id) else {
            return;
        };
        match address {
            Ok(address) => self.send(Event::Console {
                session: id,
                purpose: console.purpose,
                address: ConsoleAddress(address),
            }),
            Err(error) => self.fail(About::Console(id), error),
        }
    }

    pub(crate) fn consoles_waiting_for(&self, place: &Place) -> Vec<SessionId> {
        let consoles = self.consoles.iter();
        let waiting = consoles.filter(|(_, console)| console.waits_for(self, place));
        waiting.map(|(id, _)| *id).collect()
    }

    /// None: for new keys.
    pub(crate) fn go_on_with_console(&mut self, id: SessionId, keys: Option<KeysFuture>) {
        let Some(session) = self.consoles.get(&id).map(|c| c.session.clone()) else {
            return;
        };
        let asked = match keys {
            Some(keys) => self.wait_for_keys(&session, keys),
            None => self.ask_for_keys(session),
        };
        if let Some(console) = self.consoles.get_mut(&id) {
            console.step = Step::Keys(asked);
        }
    }

    /// Whoever logs out wants no console either.
    pub(crate) fn drop_consoles_of(&mut self, place: &Place) {
        let consoles = self.consoles.iter();
        let of_place = consoles.filter(|(_, c)| self.place(&c.session).as_ref() == Some(place));
        for id in of_place.map(|(id, _)| *id).collect::<Vec<_>>() {
            self.consoles.remove(&id);
        }
    }

    /// Those of sessions that are gone.
    pub(crate) fn drop_lost_consoles(&mut self) {
        let workspace = self.store.workspace();
        self.consoles
            .retain(|id, _| workspace.session(*id).is_some());
    }
}
