//! Sessions that the person makes, edits, tests and deletes (007, contracts/service.md).

use paguri_core::keys::AccessKeys;
use paguri_core::session::{Access, Draft, Session, SessionId, SessionKind};

use crate::integrations::Answer;
use crate::sessions::{Place, Runner};
use crate::{About, Error, Event, Passed};

const NO_KEYS: paguri_core::Error =
    paguri_core::Error::WrongInput("An IAM User needs its access keys");

/// Only an IAM User has access keys.
fn keys_fit(draft: &Draft, keys: Option<&AccessKeys>) -> bool {
    keys.is_none() || matches!(draft.access, Access::User { .. })
}

impl Runner {
    pub(crate) fn create_session(&mut self, draft: Draft, keys: Option<AccessKeys>) {
        let is_user = matches!(draft.access, Access::User { .. });
        if is_user != keys.is_some() {
            return self.fail(About::SessionForm, NO_KEYS);
        }
        match self.store.change(|w| w.add_draft(draft)) {
            Err(error) => self.fail(About::SessionForm, error),
            Ok(id) => match keys {
                None => self.send(Event::Saved(id)),
                Some(keys) => self.keep_keys(id, keys, None),
            },
        }
    }

    pub(crate) fn edit_session(&mut self, id: SessionId, draft: Draft, keys: Option<AccessKeys>) {
        if !keys_fit(&draft, keys.as_ref()) {
            return self.fail(About::SessionForm, NO_KEYS);
        }
        let old = self.store.workspace().session(id).cloned();
        if let Err(error) = self.store.change(|w| w.edit_with_draft(id, draft)) {
            return self.fail(About::SessionForm, error);
        }
        let Some(old) = old else {
            return;
        };
        match keys {
            None => self.edited(&old, false),
            Some(keys) => self.keep_keys(id, keys, Some(old)),
        }
    }

    /// `old`: the session before it was edited. None for a new one.
    fn keep_keys(&mut self, id: SessionId, keys: AccessKeys, old: Option<Session>) {
        let iam = self.config.iam.clone();
        // Not stopped by anything: what the keychain has must be known.
        self.answer_with(async move { Answer::KeysKept(id, old, iam.keep(id, &keys).await) });
    }

    pub(crate) fn keys_kept(
        &mut self,
        id: SessionId,
        old: Option<Session>,
        result: Result<(), Error>,
    ) {
        match (result, old) {
            (Ok(()), None) => self.send(Event::Saved(id)),
            (Ok(()), Some(old)) => self.edited(&old, true),
            (Err(error), old) => {
                let back = self.store.change(|w| match old {
                    Some(old) => w.change_session(old),
                    None => w.delete_session(id).map(drop),
                });
                if let Err(error) = back {
                    self.fail(About::Nothing, error);
                }
                self.fail(About::SessionForm, error);
            }
        }
    }

    fn edited(&mut self, old: &Session, new_keys: bool) {
        let id = old.id();
        let new = self.store.workspace().session(id);
        let moved = new.is_some_and(|new| {
            old.profile != new.profile || old.region != new.region || old.kind != new.kind
        });
        self.send(Event::Saved(id));
        if moved || new_keys {
            self.restart(vec![id]);
        }
    }

    /// The keys of a user go first: nobody could find them without the session.
    pub(crate) fn delete_session(&mut self, id: SessionId) {
        let Some(session) = self.store.workspace().session(id) else {
            return;
        };
        if !matches!(session.kind, SessionKind::IamUser { .. }) {
            return self.remove_session(id);
        }
        for session in self.waiting_for(&Place::User(id)) {
            self.runs.remove(&session);
        }
        self.codes.forget(id);
        let iam = self.config.iam.clone();
        self.answer_with(async move { Answer::KeysForgotten(id, iam.forget(id).await) });
    }

    pub(crate) fn keys_forgotten(&mut self, id: SessionId, result: Result<(), Error>) {
        match result {
            Ok(()) => self.remove_session(id),
            Err(error) => self.fail(About::Session(id), error),
        }
    }

    /// With those that start from it.
    fn remove_session(&mut self, id: SessionId) {
        match self.store.change(|w| w.delete_session(id)) {
            Ok(gone) => {
                for session in gone {
                    self.stop(session);
                }
            }
            Err(error) => self.fail(About::Nothing, error),
        }
    }

    /// Gets keys for what is in the form and drops them. Asks the person for nothing.
    pub(crate) fn test_session(&mut self, id: SessionId, draft: Draft, keys: Option<AccessKeys>) {
        self.test = None;
        let mut workspace = self.store.workspace().clone();
        let edited = if keys_fit(&draft, keys.as_ref()) {
            workspace.edit_with_draft(id, draft)
        } else {
            Err(NO_KEYS)
        };
        let session = match edited {
            Ok(()) => workspace.session(id).cloned(),
            Err(error) => {
                let result = Err(error.into());
                return self.send(Event::Tested {
                    session: id,
                    result,
                });
            }
        };
        let Some(session) = session else {
            return;
        };
        let place = Place::of(&workspace, &session);
        if let Some(Place::Address(address)) = place
            && !workspace.address(address).is_some_and(|a| a.logged_in())
        {
            // Nothing to try without a window.
            let result = Err(Error::LoginNotFinished);
            return self.send(Event::Tested {
                session: id,
                result,
            });
        }
        let request = self.next_request();
        let task = if let SessionKind::IamUser { mfa_device } = &session.kind {
            let passed = match mfa_device {
                Some(_) => Passed::WithoutCode,
                None => Passed::Whole,
            };
            let iam = self.config.iam.clone();
            self.answer_with(async move {
                let result = iam.try_keys(&session, keys).await;
                Answer::Tested(request, id, result.map(|_| passed))
            })
        } else {
            let keys = (self.config.source)(&workspace, session);
            self.answer_with(async move {
                Answer::Tested(request, id, keys.await.map(|_| Passed::Whole))
            })
        };
        self.test = Some(self.asked(request, &task, place.as_ref()));
    }

    pub(crate) fn tested(&mut self, request: u64, id: SessionId, result: Result<Passed, Error>) {
        if self.test.take_if(|t| t.number() == request).is_some() {
            self.send(Event::Tested {
                session: id,
                result,
            });
        }
    }
}
