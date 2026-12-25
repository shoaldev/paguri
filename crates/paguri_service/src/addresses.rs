//! Logins on the pages of companies: the window, Continue, the end of a login, log out (012,
//! contracts/service.md).

use std::collections::{HashMap, HashSet};

use paguri_aws::LoginResponse;
use paguri_core::address::{Address, AddressId};
use paguri_core::session::{LoginRole, Session, SessionId, SessionKind};

use crate::browser::Closed;
use crate::integrations::{Answer, Owner, Task};
use crate::sessions::{Place, Run, Runner};
use crate::{About, Error, Event, Link};

#[derive(Default)]
pub(crate) struct Addresses {
    /// Goes up with every login, so that an answer about an older one is recognized.
    numbers: HashMap<AddressId, u64>,
    /// The person was told that the company wants them, and has not logged in since.
    needed: HashSet<AddressId>,
    /// Sessions that ended for want of a login; they start with the next one.
    stopped: HashMap<AddressId, Vec<SessionId>>,
    leaving: HashMap<AddressId, Leaving>,
}

/// The browser profile is being deleted.
struct Leaving {
    request: u64,
    then: Then,
    _task: Task,
}

enum Then {
    LogOut,
    Edit(String),
    Delete,
}

impl Addresses {
    pub(crate) fn number(&self, id: AddressId) -> u64 {
        self.numbers.get(&id).copied().unwrap_or_default()
    }

    pub(crate) fn leaves(&self, id: AddressId) -> bool {
        self.leaving.contains_key(&id)
    }

    pub(crate) fn is_needed(&self, id: AddressId) -> bool {
        self.needed.contains(&id)
    }
}

impl Runner {
    pub(crate) fn address_links(&self) -> Vec<(Address, Link)> {
        let addresses = self.store.workspace().addresses().iter();
        let link = |address: &Address| {
            let id = address.id();
            let busy = self.addresses.leaves(id) || self.integrations.logs_in(&Owner::Address(id));
            let link = match (busy, address.logged_in()) {
                (true, _) => Link::Busy,
                (false, true) => Link::LoggedIn,
                (false, false) => Link::LoggedOut,
            };
            (address.clone(), link)
        };
        addresses.map(link).collect()
    }

    pub(crate) fn is_logged_in(&self, id: AddressId) -> bool {
        let address = self.store.workspace().address(id);
        address.is_some_and(Address::logged_in)
    }

    pub(crate) fn note_login(&mut self, id: AddressId, logged_in: bool) {
        if self.is_logged_in(id) != logged_in
            && let Err(error) = self.store.change(|w| w.note_login(id, logged_in))
        {
            self.fail(About::Address(id), error);
        }
    }

    /// The window opens when it is its turn.
    pub(crate) fn log_in_to(&mut self, id: AddressId) {
        if self.store.workspace().address(id).is_some() && !self.addresses.leaves(id) {
            self.queue(Owner::Address(id));
        }
    }

    /// From the message that a login is needed: what stopped for it starts again.
    pub(crate) fn log_in_again(&mut self, id: AddressId) {
        for session in self.addresses.stopped.remove(&id).unwrap_or_default() {
            if self.store.workspace().session(session).is_some() {
                self.start(session, None);
            }
        }
        if !self.is_logged_in(id) {
            self.log_in_to(id);
        }
    }

    pub(crate) fn show_window(&self) {
        let waiting = self.integrations.window();
        if let Some(window) = waiting.filter(|w| !w.getting)
            && let Some(address) = self.store.workspace().address(window.address)
        {
            self.config.saml.show(address);
        }
    }

    /// The login is done, or, if it is not `expected`, the person has only closed the window.
    pub(crate) fn continue_login(&mut self, expected: bool) {
        let waiting = self.integrations.window();
        let Some(window) = waiting.filter(|w| !w.getting) else {
            return;
        };
        let Some(address) = self.store.workspace().address(window.address) else {
            return;
        };
        let response = self.config.saml.after_login(address);
        let request = self.next_request();
        // The window ends with the task that it replaces, and the response waits for that.
        let task = self.spawn(async move { Answer::Response(request, response.await) });
        self.integrations.get_response(request, expected, task);
    }

    pub(crate) fn window_ended(&mut self, request: u64, result: Result<Closed, Error>) {
        if !self.integrations.is_attempt(request) {
            return;
        }
        match result {
            Ok(closed) => self.continue_login(closed == Closed::LoggedIn),
            Err(error) => {
                let Some((Owner::Address(id), _)) = self.integrations.end_attempt(request) else {
                    return;
                };
                self.give_up_starts(&Place::Address(id));
                self.fail(About::Address(id), error);
                self.next_login();
            }
        }
    }

    pub(crate) fn response_came(&mut self, request: u64, result: Result<LoginResponse, Error>) {
        let ended = self.integrations.end_attempt(request);
        let Some((Owner::Address(id), expected)) = ended else {
            return;
        };
        match result {
            Ok(response) => self.logged_in_with(id, response),
            Err(error) => {
                self.give_up_starts(&Place::Address(id));
                if error == Error::LoginNotFinished {
                    self.note_login(id, false);
                }
                // Who closes the window has changed their mind.
                if expected || error != Error::LoginNotFinished {
                    self.fail(About::Address(id), error);
                }
            }
        }
        self.next_login();
    }

    /// The response is for the session that waited first, or a console; the others ask for one of their own.
    fn logged_in_with(&mut self, id: AddressId, response: LoginResponse) {
        *self.addresses.numbers.entry(id).or_default() += 1;
        self.addresses.stopped.remove(&id);
        self.login_works(id);
        let mut waiting = self.waiting_for(&Place::Address(id));
        waiting.sort_unstable();
        let mut consoles = self.consoles_waiting_for(&Place::Address(id));
        consoles.sort_unstable();
        let start = waiting
            .first()
            .and_then(|first| match self.runs.get(first) {
                Some(Run::Pending { session, .. }) => Some(session.clone()),
                _ => None,
            });
        let console = consoles.first().and_then(|first| self.consoles.get(first));
        let console = console.map(|c| c.session().clone());
        let is_start = start.is_some();
        if let Some(session) = start.or(console) {
            let saml = self.config.saml.clone();
            let (iam, of_session) = (self.config.iam.clone(), session.clone());
            let assumer = self.store.workspace().assumer_of(&session);
            let keys = Box::pin(async move {
                match assumer {
                    None => saml.keys(&of_session, response).await,
                    Some(assumer) => {
                        let keys = saml.keys(&assumer, response).await;
                        iam.assume(&of_session, keys).await
                    }
                }
            });
            if is_start {
                let asked = self.wait_for_keys(&session, keys);
                if let Some(Run::Pending { request, .. }) = self.runs.get_mut(&session.id()) {
                    *request = Some(asked);
                }
            } else {
                self.go_on_with_console(session.id(), Some(keys));
            }
        }
        self.ask_after_login(&Place::Address(id));
        self.renew_failed_ones(&Place::Address(id));
    }

    /// Also seen by a renewal that worked.
    pub(crate) fn login_works(&mut self, id: AddressId) {
        self.addresses.needed.remove(&id);
        self.note_login(id, true);
    }

    /// Renewals fail for want of the person. Said once until the next login.
    pub(crate) fn login_needed(&mut self, id: AddressId) {
        self.note_login(id, false);
        if !self.addresses.needed.insert(id) {
            return;
        }
        let sessions = self.active_of(&Place::Address(id));
        let ends = sessions.iter().filter_map(|s| self.ends_at(*s));
        if let Some(ends_at) = ends.min() {
            self.send(Event::LoginNeeded {
                address: id,
                ends_at,
                sessions,
            });
        }
    }

    pub(crate) fn remember_stopped(&mut self, id: AddressId, session: SessionId) {
        self.addresses.stopped.entry(id).or_default().push(session);
    }

    pub(crate) fn use_role(&mut self, id: SessionId, role: LoginRole) {
        let Some(mut session) = self.store.workspace().session(id).cloned() else {
            return;
        };
        let SessionKind::Federated {
            role_arn,
            provider_arn,
            ..
        } = &mut session.kind
        else {
            return;
        };
        (*role_arn, *provider_arn) = (role.role_arn, role.provider_arn);
        match self.store.change(|w| w.change_session(session)) {
            Ok(()) => {
                self.stop(id);
                self.start(id, None);
            }
            Err(error) => self.fail(About::Session(id), error),
        }
    }

    pub(crate) fn log_out_of(&mut self, id: AddressId) {
        self.stop_all_of(&Place::Address(id));
        self.leave(id, Then::LogOut);
    }

    pub(crate) fn edit_address(&mut self, id: AddressId, url: String) {
        let mut workspace = self.store.workspace().clone();
        if let Err(error) = workspace.edit_address(id, &url) {
            return self.fail(About::Address(id), error);
        }
        if workspace != *self.store.workspace() {
            self.leave(id, Then::Edit(url));
        }
    }

    pub(crate) fn delete_address(&mut self, id: AddressId) {
        let mut workspace = self.store.workspace().clone();
        match workspace.delete_address(id) {
            Ok(()) => self.leave(id, Then::Delete),
            Err(error) => self.fail(About::Address(id), error),
        }
    }

    /// Ends its browser and deletes the profile. The number of an address is never used again, but
    /// what is left of a login must not stay on the disk.
    fn leave(&mut self, id: AddressId, then: Then) {
        if self.store.workspace().address(id).is_none() || self.addresses.leaves(id) {
            return;
        }
        self.integrations.forget_owner(&Owner::Address(id));
        self.give_up_starts(&Place::Address(id));
        let request = self.next_request();
        let forget = self.config.saml.forget(id);
        let task = self.spawn(async move { Answer::Forgotten(id, request, forget.await) });
        let leaving = Leaving {
            request,
            then,
            _task: task,
        };
        self.addresses.leaving.insert(id, leaving);
        self.next_login();
    }

    pub(crate) fn forgotten(&mut self, id: AddressId, request: u64, result: Result<(), Error>) {
        let leaving = &mut self.addresses.leaving;
        if leaving.get(&id).is_none_or(|l| l.request != request) {
            return;
        }
        let Some(Leaving { then, .. }) = leaving.remove(&id) else {
            return;
        };
        if let Err(error) = result {
            return self.fail(About::Address(id), error);
        }
        *self.addresses.numbers.entry(id).or_default() += 1;
        self.addresses.needed.remove(&id);
        self.addresses.stopped.remove(&id);
        let sessions = self.store.workspace().sessions().iter();
        let of_address = sessions.filter(|s| self.place(s) == Some(Place::Address(id)));
        for session in of_address.map(Session::id).collect::<Vec<_>>() {
            self.stopped.remove(&session);
        }
        match then {
            Then::LogOut => self.note_login(id, false),
            Then::Edit(url) => {
                let active = self.active_of(&Place::Address(id));
                self.change_and_restart(active, |w| w.edit_address(id, &url));
            }
            Then::Delete => {
                if let Err(error) = self.store.change(|w| w.delete_address(id)) {
                    self.fail(About::Address(id), error);
                }
            }
        }
    }
}
