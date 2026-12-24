//! Sessions that wait for the MFA code of an IAM User (007, research R5).

use std::collections::{HashMap, HashSet, VecDeque};

use paguri_core::session::SessionId;
use secrecy::{ExposeSecret, SecretString};

use crate::integrations::{Answer, Task};
use crate::sessions::{Place, Runner};
use crate::{About, AskedCode, AwsError, Error, Event};

const DIGITS: usize = 6;

#[derive(Default)]
pub(crate) struct Codes {
    /// Goes up with every accepted code, so that an answer about an older one is recognized.
    numbers: HashMap<SessionId, u64>,
    /// Active sessions need a new code: the person was told, and has not given one since.
    needed: HashSet<SessionId>,
    /// The first one is asked for.
    users: VecDeque<SessionId>,
    refused: u32,
    checking: Option<(u64, Task)>,
}

impl Codes {
    pub(crate) fn number(&self, user: SessionId) -> u64 {
        self.numbers.get(&user).copied().unwrap_or_default()
    }

    pub(crate) fn asked(&self) -> Option<AskedCode> {
        self.users.front().map(|user| AskedCode {
            session: *user,
            refused: self.refused,
            checking: self.checking.is_some(),
        })
    }

    pub(crate) fn ask(&mut self, user: SessionId) {
        if !self.users.contains(&user) {
            self.users.push_back(user);
        }
    }

    pub(crate) fn is_needed(&self, user: SessionId) -> bool {
        self.needed.contains(&user)
    }

    /// A check that goes on ends.
    pub(crate) fn forget(&mut self, user: SessionId) {
        if self.users.front() == Some(&user) {
            self.refused = 0;
            self.checking = None;
        }
        self.users.retain(|u| *u != user);
    }
}

impl Runner {
    pub(crate) fn enter_code(&mut self, user: SessionId) {
        if self.store.workspace().session(user).is_some() {
            self.codes.ask(user);
        }
    }

    pub(crate) fn confirm_code(&mut self, user: SessionId, code: SecretString) {
        let asked = self.codes.asked();
        if asked.is_none_or(|a| a.session != user || a.checking) {
            return;
        }
        let Some(session) = self.store.workspace().session(user).cloned() else {
            return;
        };
        let digits = code.expose_secret();
        if digits.len() != DIGITS || !digits.chars().all(|c| c.is_ascii_digit()) {
            self.codes.refused += 1;
            return;
        }
        let request = self.next_request();
        let iam = self.config.iam.clone();
        let task = self.spawn(async move {
            Answer::CodeChecked(user, request, iam.confirm(&session, code).await)
        });
        self.codes.checking = Some((request, task));
    }

    pub(crate) fn code_checked(
        &mut self,
        user: SessionId,
        request: u64,
        result: Result<(), Error>,
    ) {
        let checking = &mut self.codes.checking;
        if checking.take_if(|(r, _)| *r == request).is_none() {
            return;
        }
        match result {
            Ok(()) => {
                self.codes.forget(user);
                self.codes.needed.remove(&user);
                *self.codes.numbers.entry(user).or_default() += 1;
                self.send(Event::CodeAccepted(user));
                self.ask_after_login(&Place::User(user));
                self.renew_failed_ones(&Place::User(user));
            }
            Err(Error::Aws(AwsError::WrongCode)) => self.codes.refused += 1,
            Err(error) => {
                self.codes.forget(user);
                self.give_up_starts(&Place::User(user));
                self.fail(About::Session(user), error);
            }
        }
    }

    pub(crate) fn cancel_code(&mut self) {
        if let Some(asked) = self.codes.asked() {
            self.codes.forget(asked.session);
            self.give_up_starts(&Place::User(asked.session));
        }
    }

    /// A renewal failed for want of a code. No dialog by itself; said once until the next code.
    pub(crate) fn code_needed(&mut self, user: SessionId) {
        if !self.codes.needed.insert(user) {
            return;
        }
        let sessions = self.active_of(&Place::User(user));
        let ends = sessions.iter().filter_map(|s| self.ends_at(*s));
        if let Some(ends_at) = ends.min() {
            self.send(Event::CodeNeeded {
                session: user,
                ends_at,
                sessions,
            });
        }
    }
}
