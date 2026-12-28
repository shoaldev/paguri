//! What went wrong, in words that say what to do (004, contracts/window.md, Messages).

use std::time::SystemTime;

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::{
    App, Div, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _, WeakEntity,
    Window, div, px,
};
use jiff::ZonedDateTime;
use paguri_core::address::AddressId;
use paguri_core::integration::IntegrationId;
use paguri_core::list::full_name;
use paguri_core::profile::ProfileName;
use paguri_core::session::{Assumer, Session, SessionId, SessionKind, State, role_name};
use paguri_service::{About, AwsError as Aws, Error, Event, Kind, Passed, Purpose, Snapshot, Step};

use crate::assets::{Icon, icon};
use crate::theme::{self, TextSize as _, color};
use crate::widgets::{button, on_click, pressable};
use crate::window::MainWindow;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub level: Level,
    /// Until it is closed; the others leave by themselves.
    pub stays: bool,
    pub title: String,
    pub text: String,
    /// A button, and the number of the integration, the address or the IAM User that it is for.
    pub offers: Option<(&'static str, u64)>,
}

const LOG_IN: &str = "Log in";
pub const ENTER_CODE: &str = "Enter code";
const OPEN_PAGE: &str = "Open page";
pub const RESTART: &str = "Restart to update";

/// The assumer of a chained session.
pub struct StartsFrom {
    pub name: String,
    /// An IAM User with an MFA device.
    pub has_device: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Error,
    Warning,
    Information,
    Success,
}

impl Message {
    /// An error stays.
    fn new(level: Level, title: String, text: impl Into<String>) -> Self {
        Self {
            level,
            stays: level == Level::Error,
            title,
            text: text.into(),
            offers: None,
        }
    }

    fn offering(mut self, button: &'static str, number: u64) -> Self {
        self.stays = true;
        self.offers = Some((button, number));
        self
    }
}

/// "1 session", "2 active sessions".
pub fn sessions(number: usize, which: &str) -> String {
    let s = if number == 1 { "" } else { "s" };
    format!("{number} {which}session{s}")
}

/// "A", "A and B", "A, B and C", and only their number when there are more.
pub fn names(all: &[&str]) -> String {
    match all {
        [one] => (*one).to_owned(),
        [first @ .., last] if all.len() <= 3 => format!("{} and {last}", first.join(", ")),
        _ => sessions(all.len(), ""),
    }
}

/// Hours and minutes where the computer is.
pub fn local_time(time: SystemTime) -> String {
    let zoned = ZonedDateTime::try_from(time);
    zoned.map_or_else(|_| "--:--".into(), |t| t.strftime("%H:%M").to_string())
}

/// Its session may be away until the next login.
pub fn starts_from(sessions: &[(Session, State)], assumer: &Assumer) -> StartsFrom {
    let mut sessions = sessions.iter();
    if let Some((s, _)) = sessions.find(|(s, _)| Assumer::of(s).as_ref() == Some(assumer)) {
        return StartsFrom {
            name: s.alias.clone(),
            has_device: matches!(
                &s.kind,
                SessionKind::IamUser {
                    mfa_device: Some(_)
                }
            ),
        };
    }
    let name = match assumer {
        Assumer::Role {
            account_id, role, ..
        } => format!("{} in {account_id}", role_name(role)),
        Assumer::Session(_) => "The session it starts from".into(),
    };
    StartsFrom {
        name,
        has_device: false,
    }
}

/// What is said about an event, and the number of what it is about: a session, an integration or an
/// address, which are never the same, `NETWORK`, or 0. None if the window shows something else.
pub fn about(event: &Event, snapshot: &Snapshot) -> Option<(Message, u64)> {
    let session = |id: SessionId| snapshot.sessions.iter().find(|(s, _)| s.id() == id);
    let name = |id| session(id).map(|(s, _)| s.alias.as_str());
    let named = |ids: &[SessionId]| ids.iter().filter_map(|id| name(*id)).collect::<Vec<_>>();
    let alias = |id| {
        let mut integrations = snapshot.integrations.iter();
        let found = integrations.find(|(i, _)| i.id() == id);
        found.map_or("", |(i, _)| i.alias.as_str())
    };
    Some(match event {
        Event::Failed {
            about: About::NewIntegration,
            ..
        } => return None,
        Event::Failed {
            about: About::Address(id),
            error,
        } => (failed(None, None, false, error), id.number()),
        Event::Failed {
            about: About::Integration(id, step),
            error,
        } => (integration_failed(alias(*id), *step, error), id.number()),
        Event::Failed {
            about: About::Session(id),
            error,
        } => {
            let found = session(*id);
            let renewing = found.is_some_and(|(_, state)| *state == State::Active);
            let assumer = found.and_then(|(s, _)| s.assumer());
            let assumer = assumer.map(|a| starts_from(&snapshot.sessions, a));
            let message = failed(name(*id), assumer.as_ref(), renewing, error);
            (message, id.number())
        }
        Event::Failed {
            about: About::Console(id),
            error,
        } => {
            let assumer = session(*id).and_then(|(s, _)| s.assumer());
            let assumer = assumer.map(|a| starts_from(&snapshot.sessions, a));
            let message = console_failed(name(*id), assumer.as_ref(), error);
            (message, id.number())
        }
        Event::Console {
            purpose: Purpose::Copy,
            session: id,
            ..
        } => (address_copied(&session(*id)?.0), id.number()),
        Event::Failed {
            about: About::Nothing | About::SessionForm,
            error,
        } => (failed(None, None, false, error), 0),
        Event::NoNetwork { ends_at } => (no_network(*ends_at, SystemTime::now()), NETWORK),
        Event::LoginEnds {
            integration: id,
            ends_at,
            active,
        } => {
            let message = login_ends(*id, alias(*id), &local_time(*ends_at), *active);
            (message, id.number())
        }
        Event::LoginEnded {
            integration: id,
            stopped,
        } => (login_ended(*id, alias(*id), stopped.len()), id.number()),
        Event::LoginNeeded {
            address: id,
            ends_at,
            sessions,
        } => (login_needed(*id, &named(sessions), *ends_at), id.number()),
        Event::CodeNeeded {
            session: id,
            ends_at,
            sessions,
        } => {
            let user = name(*id).unwrap_or_default();
            let message = code_needed(*id, user, &named(sessions), *ends_at);
            (message, id.number())
        }
        Event::NewVersion(version) => (new_version(version), NEW_VERSION),
        Event::UpdateReady(version) => {
            let automatic = snapshot.looks_for_versions;
            (update_ready(version, automatic), NEW_VERSION)
        }
        Event::UpdateFailed { version, why } => (update_failed(version, why), NEW_VERSION),
        Event::NoRoles(id) => (no_roles(alias(*id)), id.number()),
        Event::StoppedByAnother {
            stopped,
            by,
            profile,
        } => {
            let ((old, _), (new, _)) = (session(*stopped)?, session(*by)?);
            (stopped_by_another(old, new, profile), stopped.number())
        }
        Event::Changed(_)
        | Event::Console { .. }
        | Event::Show
        | Event::Restart
        | Event::NetworkBack
        | Event::AskToReplace { .. }
        | Event::CodeAccepted(_)
        | Event::Saved(_)
        | Event::Tested { .. }
        | Event::ChooseRole { .. } => return None,
    })
}

pub fn login_ends(id: IntegrationId, alias: &str, time: &str, active: usize) -> Message {
    let title = titled(Some(alias), &format!("login ends at {time}"));
    let text = format!("{} will stop.", sessions(active, "active "));
    Message::new(Level::Warning, title, text).offering(LOG_IN, id.number())
}

pub fn login_ended(id: IntegrationId, alias: &str, stopped: usize) -> Message {
    let text = format!(
        "{} stopped. Start one to log in again.",
        sessions(stopped, "")
    );
    Message::new(Level::Warning, titled(Some(alias), "login ended"), text)
        .offering(LOG_IN, id.number())
}

/// The company wants the person before the keys end.
pub fn login_needed(id: AddressId, active: &[&str], ends_at: SystemTime) -> Message {
    let work = if active.len() == 1 { "works" } else { "work" };
    let text = format!("{} {work} until {}.", names(active), local_time(ends_at));
    let title = "Your company wants you to log in again".into();
    Message::new(Level::Warning, title, text).offering(LOG_IN, id.number())
}

/// Only the person has the code, and the keys end.
pub fn code_needed(id: SessionId, user: &str, active: &[&str], ends_at: SystemTime) -> Message {
    let work = if active.len() == 1 { "works" } else { "work" };
    let text = format!("{} {work} until {}.", names(active), local_time(ends_at));
    let title = format!("{user} needs a new MFA code");
    Message::new(Level::Warning, title, text).offering(ENTER_CODE, id.number())
}

/// The number that a message about the network has; no session or integration has it.
pub const NETWORK: u64 = u64::MAX;

/// The same for the missing tray.
pub const NO_TRAY: u64 = u64::MAX - 1;

/// The same for a new version of Paguri.
pub const NEW_VERSION: u64 = u64::MAX - 2;

/// Of the button of a message that restarts Paguri.
const UPDATE: u64 = u64::MAX - 3;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

fn new_version(version: &impl std::fmt::Display) -> Message {
    let text = format!("You have {VERSION}. The page says what is new and how to get it.");
    let title = format!("Paguri {version} is out");
    Message::new(Level::Information, title, text).offering(OPEN_PAGE, NEW_VERSION)
}

/// `automatic`: Quit puts it in place too.
fn update_ready(version: &impl std::fmt::Display, automatic: bool) -> Message {
    let text = if automatic {
        "It is installed when you quit Paguri, or now."
    } else {
        "A restart installs it."
    };
    let title = format!("Paguri {version} is ready");
    Message::new(Level::Information, title, text).offering(RESTART, UPDATE)
}

fn update_failed(version: &impl std::fmt::Display, why: &str) -> Message {
    let title = format!("Paguri {version} was not installed");
    Message::new(Level::Warning, title, why).offering(OPEN_PAGE, NEW_VERSION)
}

/// Said once ever.
pub fn no_tray() -> Message {
    let text = "Closing the window minimizes it, and Paguri runs on. On GNOME an extension for \
                AppIndicator shows the icon.";
    let title = "No tray on this desktop".into();
    let mut message = Message::new(Level::Information, title, text);
    message.stays = true;
    message
}

/// Until the network is back. `ends_at`: of the first keys.
pub fn no_network(ends_at: SystemTime, now: SystemTime) -> Message {
    let text = if now < ends_at {
        let time = local_time(ends_at);
        format!("Active sessions work until {time}. Paguri keeps trying.")
    } else {
        "The keys of your sessions ended. Paguri gets new ones when the network is back.".into()
    };
    let mut message = Message::new(Level::Warning, "No connection to AWS".into(), text);
    message.stays = true;
    message
}

/// What a test in the form of a session said. `alias`: of that session.
pub fn tested(
    alias: &str,
    assumer: Option<&StartsFrom>,
    result: &Result<Passed, Error>,
) -> Message {
    let who = assumer.map_or(alias, |a| &a.name);
    let passed = |text| Message::new(Level::Success, "Test passed".into(), text);
    let first = |title: &str| {
        let text = format!("Start {who}, then test again.");
        Message::new(Level::Warning, title.into(), text)
    };
    match result {
        Ok(Passed::Whole) => passed("Credentials can be generated. None were saved."),
        Ok(Passed::WithoutCode) => {
            passed("The access keys work. The MFA code is asked for when the session starts.")
        }
        Err(Error::CodeNeeded) => first("MFA code needed"),
        Err(error) if error.kind() == Kind::NotSignedIn => first("Log in first"),
        Err(error) => failed(None, assumer, false, error),
    }
}

pub fn no_roles(alias: &str) -> Message {
    Message::new(
        Level::Information,
        titled(Some(alias), "no roles found"),
        "No account is assigned to you yet. Ask your AWS administrator.",
    )
}

/// 005, contracts/window.md, Messages.
pub fn integration_failed(alias: &str, step: Step, error: &Error) -> Message {
    use Level::{Error as Wrong, Warning};
    let sentence = || format!("{error}.");
    let (level, title, text) = match (step, error.kind()) {
        (_, Kind::KeychainUnavailable) => (
            Wrong,
            "system vault is locked",
            "Unlock the keychain, then try again.".into(),
        ),
        (_, Kind::AwsFileNotWritable) => (Wrong, "cannot use the file", sentence()),
        (Step::LogOut, _) => (
            Warning,
            "logged out only here",
            "AWS could not be reached. The login ends there by itself.".into(),
        ),
        (Step::LogIn, Kind::NotSignedIn) => (
            Warning,
            "login timed out",
            "Sync the integration to try again.".into(),
        ),
        (Step::LogIn, Kind::AccessDenied) => (
            Wrong,
            "login was not allowed",
            "You chose Deny on the AWS page.".into(),
        ),
        (Step::LogIn, Kind::NoNetwork) => (
            Wrong,
            "no connection to AWS",
            "Check the network and the proxy, then sync again.".into(),
        ),
        (Step::LogIn, Kind::SlowedDown) => (Wrong, "AWS is busy", "Sync again in a moment.".into()),
        (Step::Sync, Kind::NoNetwork) => (
            Wrong,
            "no connection to AWS",
            "The sessions are as they were. Sync again.".into(),
        ),
        (Step::Sync, Kind::SlowedDown) => (
            Wrong,
            "AWS is busy",
            "The sessions are as they were. Sync again.".into(),
        ),
        _ => (Wrong, "something went wrong", sentence()),
    };
    Message::new(level, titled(Some(alias), title), text)
}

/// `renewing`: the session was active, so its keys still work.
pub fn failed(
    alias: Option<&str>,
    assumer: Option<&StartsFrom>,
    renewing: bool,
    error: &Error,
) -> Message {
    let starts_from = assumer.map_or("The session it starts from", |a| &a.name);
    // The access keys are those of the IAM User.
    let alias = match (error, assumer) {
        (Error::NoAccessKeys | Error::Aws(Aws::KeysRefused), Some(user)) => Some(&*user.name),
        _ => alias,
    };
    let sentence = || format!("{error}.");
    let (is_error, title, text) = match (error, error.kind()) {
        (Error::KeysEnded, _) => (
            true,
            "stopped",
            "Its keys ended and there were no new ones. Start it again.".into(),
        ),
        (Error::EntryChanged(_), _) => (
            true,
            "stopped",
            "Another program changed the profile. Start the session again.".into(),
        ),
        (Error::NoBrowser, _) => (true, "no browser for the login", sentence()),
        (Error::LoginNotFinished, _) => (true, "the login did not finish", sentence()),
        (Error::LoginWindowOpen, _) => (true, "the login window is still open", sentence()),
        (Error::NoRole, _) => (true, "no role for AWS", sentence()),
        (Error::Aws(Aws::LoginRefused), _) => (true, "AWS refused the login", sentence()),
        (Error::Aws(Aws::LoginTooOld), _) => (true, "the login was too old", sentence()),
        (Error::Aws(Aws::RegionOff), _) => (true, "the region is off", sentence()),
        (Error::Aws(Aws::KeysRefused), _) => (
            true,
            "AWS refused the access keys",
            "Check them, and the clock of this computer.".into(),
        ),
        (Error::NoAccessKeys, _) => (true, "no access keys", sentence()),
        (Error::Aws(Aws::ConsoleRefused), _) => (true, "no web console", sentence()),
        (Error::ProgramGone | Error::Core(paguri_core::Error::PathNotUsable), _) => {
            (true, "did not start", sentence())
        }
        (Error::Aws(Aws::RoleRefused), _) => {
            let mut text =
                format!("{starts_from} may not assume this role. Its trust policy must allow it.");
            if !assumer.is_some_and(|a| a.has_device) {
                text += " A role that asks for an MFA code can only start from an IAM User with \
                         an MFA device.";
            }
            (true, "access denied", text)
        }
        (Error::AssumerRefused, _) => {
            let choose = "Edit the session and choose another assumer.";
            let text = format!("{starts_from} is not allowed any more. {choose}");
            (true, "access denied", text)
        }
        (Error::AssumerLacksRole, _) => {
            let text = format!(
                "The login of {starts_from} does not include its role. Start {starts_from} to \
                 choose another."
            );
            (true, "access denied", text)
        }
        // Only from a test: a start lets the person choose.
        (Error::OtherRoles(_), _) => (true, "access denied", sentence()),
        (_, Kind::AccessDenied) => (
            true,
            "access denied",
            "AWS refused the role. It may have been removed; sync to update the list.".into(),
        ),
        (_, Kind::NoNetwork) => (
            true,
            "no connection to AWS",
            "Check the network and the proxy, then start the session again.".into(),
        ),
        (_, Kind::SlowedDown) if renewing => (
            false,
            "AWS is busy",
            "The session works until its keys end. Paguri keeps trying.".into(),
        ),
        (_, Kind::SlowedDown) => (
            true,
            "AWS is busy",
            "Start the session again in a moment.".into(),
        ),
        (_, Kind::KeychainUnavailable) => (
            true,
            "system vault is locked",
            "Unlock the keychain to use your sessions.".into(),
        ),
        (_, Kind::AwsFileNotWritable) => (true, "cannot use the file", sentence()),
        (_, Kind::NotSignedIn | Kind::WrongInput | Kind::Unexpected) => {
            (true, "something went wrong", sentence())
        }
    };
    let level = if is_error {
        Level::Error
    } else {
        Level::Warning
    };
    Message::new(level, titled(alias, title), text)
}

/// The session was not to start, so nobody is told to start it again.
pub fn console_failed(alias: Option<&str>, assumer: Option<&StartsFrom>, error: &Error) -> Message {
    let mut message = failed(alias, assumer, false, error);
    for (start, open) in [
        ("Start the session again", "Open the web console again"),
        ("start the session again", "open the web console again"),
        ("then start again", "then open the web console again"),
    ] {
        message.text = message.text.replace(start, open);
    }
    message
}

pub fn address_copied(session: &Session) -> Message {
    let text = format!(
        "Whoever has it can get into AWS as {}. It works for 15 minutes.",
        full_name(session)
    );
    Message::new(Level::Warning, "Web console address copied".into(), text)
}

/// Two sessions with one profile: the later one has it.
pub fn stopped_by_another(old: &Session, new: &Session, profile: &ProfileName) -> Message {
    Message::new(
        Level::Information,
        format!("{} stopped", full_name(old)),
        format!("{} has the same named profile, {profile}.", full_name(new)),
    )
}

fn titled(alias: Option<&str>, title: &str) -> String {
    if let Some(alias) = alias {
        return format!("{alias}: {title}");
    }
    let mut rest = title.chars();
    rest.next()
        .map(|first| first.to_uppercase().chain(rest).collect())
        .unwrap_or_default()
}

pub fn take_back(about: u64, window: &mut Window, cx: &mut App) {
    window.remove_notification1::<Message>(("message", about), cx);
}

/// `below`: under the text.
pub fn card(message: &Message, below: Option<impl IntoElement>) -> Div {
    let (shown, edge) = match message.level {
        Level::Error => (Icon::Error, theme::RED),
        Level::Warning => (Icon::Warning, theme::YELLOW),
        Level::Information => (Icon::Info, theme::PRIMARY),
        Level::Success => (Icon::Passed, theme::GREEN),
    };
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .pl(px(12.))
        .pr(px(4.))
        .py(px(10.))
        .border_l_3()
        .border_color(color(edge))
        .child(icon(shown, 16., edge))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_color(color(theme::BRIGHT))
                        .child(message.title.clone()),
                )
                .child(
                    div()
                        .mt(px(2.))
                        .text_px(12.)
                        .line_height(px(17.))
                        .text_color(color(theme::MUTED))
                        .child(message.text.clone()),
                )
                .children(below.map(|below| div().flex().child(below))),
        )
}

/// At the bottom right, in place of an older one about the same thing. `about` is the number of a
/// session or an integration, which are never the same, `NETWORK`, or 0.
pub fn show(
    message: Message,
    about: u64,
    view: WeakEntity<MainWindow>,
    window: &mut Window,
    cx: &mut App,
) {
    let note = Notification::new()
        .id1::<Message>(("message", about))
        .autohide(!message.stays)
        .p_0()
        .border_color(color(theme::BORDER_STRONG))
        .content(move |_, _, cx| {
            let note = cx.entity();
            let offer = message.offers.map(|(name, number)| {
                let (note, view) = (note.clone(), view.clone());
                let press = on_click(move |window, cx| {
                    let _ = view.update(cx, |v, cx| match number {
                        NEW_VERSION => v.open_release_page(cx),
                        UPDATE => v.restart_to_update(window, cx),
                        _ => v.log_in(number),
                    });
                    note.update(cx, |note, cx| note.dismiss(window, cx));
                });
                button("log-in-again", name, None, false, press)
                    .mt(px(8.))
                    .test_support()
            });
            let close = move |_: &_, window: &mut Window, cx: &mut App| {
                note.update(cx, |note, cx| note.dismiss(window, cx));
            };
            card(&message, offer)
                .child(
                    pressable("close-message", "Close message", Some(Box::new(close)))
                        .self_start()
                        .size(px(20.))
                        .justify_center()
                        .rounded(px(4.))
                        .hover(|s| s.bg(color(theme::BORDER_STRONG)))
                        .child(icon(Icon::Close, 14., theme::MUTED))
                        .test_support(),
                )
                .into_any_element()
        });
    window.push_notification(note, cx);
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    use paguri_core::Error as Core;
    use paguri_core::workspace::Workspace;

    fn starting(error: impl Into<Error>) -> Message {
        failed(Some("Shop"), None, false, &error.into())
    }

    fn renewing(error: impl Into<Error>) -> Message {
        failed(Some("Shop"), None, true, &error.into())
    }

    #[test]
    fn names_the_session_and_what_to_do() {
        for (message, error, title, text) in [
            (
                starting(Aws::AccessDenied),
                true,
                "access denied",
                "AWS refused the role",
            ),
            (
                starting(Aws::NoNetwork),
                true,
                "no connection to AWS",
                "Check the network",
            ),
            (
                starting(Aws::SlowedDown),
                true,
                "AWS is busy",
                "Start the session again",
            ),
            (
                renewing(Aws::SlowedDown),
                false,
                "AWS is busy",
                "The session works until",
            ),
            (
                starting(Error::KeychainUnavailable),
                true,
                "system vault is locked",
                "Unlock",
            ),
            (
                renewing(Error::KeysEnded),
                true,
                "stopped",
                "Its keys ended",
            ),
            (
                renewing(Error::EntryChanged(ProfileName::default())),
                true,
                "stopped",
                "Another program changed the profile",
            ),
            (
                starting(Core::InUse {
                    path: "/x/credentials".into(),
                }),
                true,
                "cannot use the file",
                "/x/credentials is in use",
            ),
            (
                starting(Error::NoBrowser),
                true,
                "no browser for the login",
                "Install Chrome, Edge, Brave or Chromium.",
            ),
            (
                starting(Aws::LoginRefused),
                true,
                "AWS refused the login",
                "The identity provider or the role does not accept it. Check both with your \
                 administrator.",
            ),
            (
                starting(Aws::LoginTooOld),
                true,
                "the login was too old",
                "Check the clock",
            ),
            (
                starting(Aws::RegionOff),
                true,
                "the region is off",
                "This region is not switched on",
            ),
            (
                starting(Error::LoginNotFinished),
                true,
                "the login did not finish",
                "Start the session again and choose Continue",
            ),
            (
                starting(Error::LoginWindowOpen),
                true,
                "the login window is still open",
                "Close the browser window",
            ),
            (
                starting(Error::NoRole),
                true,
                "no role for AWS",
                "Your login includes no role in AWS.",
            ),
            (
                starting(Aws::KeysRefused),
                true,
                "AWS refused the access keys",
                "Check them, and the clock",
            ),
            (
                starting(Error::NoAccessKeys),
                true,
                "no access keys",
                "Edit the session and fill in the access keys.",
            ),
            (
                starting(Error::ProgramGone),
                true,
                "did not start",
                "Paguri was moved or removed. Quit it and open it again.",
            ),
            (
                starting(Core::PathNotUsable),
                true,
                "did not start",
                "AWS tools cannot read the path of Paguri. Move it to a folder with letters, \
                 digits and spaces only.",
            ),
            (
                starting(Core::WrongInput("No")),
                true,
                "something went wrong",
                "No.",
            ),
        ] {
            assert_eq!(message.level == Level::Error, error, "{message:?}");
            assert_eq!(message.stays, error, "{message:?}");
            assert_eq!(message.title, format!("Shop: {title}"));
            assert!(message.text.starts_with(text), "{message:?}");
        }
    }

    #[test]
    fn a_chain_says_whose_fault_it_is() {
        let said = |error: Error, has_device| {
            let name = "CI User".into();
            let message = failed(
                Some("Billing"),
                Some(&StartsFrom { name, has_device }),
                false,
                &error,
            );
            format!("{}. {}", message.title, message.text)
        };
        let refused = "Billing: access denied. CI User may not assume this role. Its trust policy must \
                       allow it.";
        assert_eq!(said(Aws::RoleRefused.into(), true), refused);
        let more = " A role that asks for an MFA code can only start from an IAM User with an MFA \
                    device.";
        assert_eq!(
            said(Aws::RoleRefused.into(), false),
            format!("{refused}{more}")
        );
        for (error, expected) in [
            (
                Error::AssumerRefused,
                "Billing: access denied. CI User is not allowed any more. Edit the session and \
                 choose another assumer.",
            ),
            (
                Error::AssumerLacksRole,
                "Billing: access denied. The login of CI User does not include its role. Start \
                 CI User to choose another.",
            ),
            (
                Aws::KeysRefused.into(),
                "CI User: AWS refused the access keys. Check them, and the clock of this computer.",
            ),
            (
                Error::NoAccessKeys,
                "CI User: no access keys. Edit the session and fill in the access keys.",
            ),
        ] {
            assert_eq!(said(error, true), expected);
        }
    }

    #[test]
    fn a_test_says_what_to_do_first() {
        let assumer = StartsFrom {
            name: "Shop".into(),
            has_device: false,
        };
        let said = |assumer, result| {
            let message = tested("Billing", assumer, &result);
            format!("{}. {}", message.title, message.text)
        };
        for (assumer, result, expected) in [
            (
                None,
                Ok(Passed::Whole),
                "Test passed. Credentials can be generated. None were saved.",
            ),
            (
                None,
                Ok(Passed::WithoutCode),
                "Test passed. The access keys work. The MFA code is asked for when the session \
                 starts.",
            ),
            (
                Some(&assumer),
                Err(Aws::NotSignedIn.into()),
                "Log in first. Start Shop, then test again.",
            ),
            (
                None,
                Err(Error::LoginNotFinished),
                "Log in first. Start Billing, then test again.",
            ),
            (
                Some(&assumer),
                Err(Error::CodeNeeded),
                "MFA code needed. Start Shop, then test again.",
            ),
            (
                None,
                Err(Aws::KeysRefused.into()),
                "AWS refused the access keys. Check them, and the clock of this computer.",
            ),
        ] {
            assert_eq!(said(assumer, result), expected);
        }
    }

    #[test]
    fn without_a_network_it_says_how_long_the_keys_work() {
        let now = SystemTime::now();
        let ends_at = now + std::time::Duration::from_secs(60);
        let message = no_network(ends_at, now);
        assert_eq!(message.title, "No connection to AWS");
        let time = local_time(ends_at);
        assert_eq!(
            message.text,
            format!("Active sessions work until {time}. Paguri keeps trying.")
        );
        assert!(message.stays && message.level == Level::Warning);
        assert_eq!(
            no_network(now, now).text,
            "The keys of your sessions ended. Paguri gets new ones when the network is back."
        );
    }

    #[test]
    fn without_a_session_the_title_stands_alone() {
        let message = failed(None, None, false, &Error::KeychainUnavailable);
        assert_eq!(message.title, "System vault is locked");
    }

    #[test]
    fn an_integration_says_what_to_do() {
        use Level::{Error as Wrong, Warning};
        for (step, error, level, title, text) in [
            (
                Step::LogIn,
                Aws::TimedOut,
                Warning,
                "login timed out",
                "Sync the integration",
            ),
            (
                Step::LogIn,
                Aws::AccessDenied,
                Wrong,
                "login was not allowed",
                "You chose Deny",
            ),
            (
                Step::LogIn,
                Aws::NoNetwork,
                Wrong,
                "no connection to AWS",
                "Check the network",
            ),
            (
                Step::Sync,
                Aws::NoNetwork,
                Wrong,
                "no connection to AWS",
                "The sessions are as",
            ),
            (
                Step::Sync,
                Aws::SlowedDown,
                Wrong,
                "AWS is busy",
                "The sessions are as",
            ),
            (
                Step::Sync,
                Aws::NotSignedIn,
                Wrong,
                "something went wrong",
                "You are not signed",
            ),
            (
                Step::LogOut,
                Aws::NoNetwork,
                Warning,
                "logged out only here",
                "AWS could not be",
            ),
        ] {
            let message = integration_failed("Example Corp", step, &error.into());
            assert_eq!(message.level, level, "{message:?}");
            assert_eq!(message.title, format!("Example Corp: {title}"));
            assert!(message.text.starts_with(text), "{message:?}");
        }
        for step in [Step::LogIn, Step::Sync, Step::LogOut] {
            let message = integration_failed("X", step, &Error::KeychainUnavailable);
            assert_eq!(message.title, "X: system vault is locked");
        }
        assert_eq!(no_roles("X").level, Level::Information);
        assert!(!no_roles("X").stays);
    }

    #[test]
    fn says_who_has_the_profile_now() {
        let mut workspace = Workspace::default();
        let start_url = "https://example.awsapps.com/start";
        let company = workspace.add_integration("Example".into(), start_url, "eu-west-1".into());
        let company = company.unwrap();
        let mut add = |alias: &str, kind| {
            let profile = ProfileName::default();
            let id = workspace.add_session(alias.into(), kind, profile, "eu-west-1".into());
            workspace.session(id.unwrap()).unwrap().clone()
        };
        let role = |role: &str| SessionKind::SingleSignOn {
            integration: company,
            account_id: "111122223333".into(),
            role: role.into(),
        };
        let old = add("Shop Production", role("ReadOnlyAccess"));
        let new = add("Shop Production", role("AdministratorAccess"));
        let profile = ProfileName::new("shop-prod").unwrap();
        let message = stopped_by_another(&old, &new, &profile);
        assert_eq!(message.title, "Shop Production · ReadOnlyAccess stopped");
        assert_eq!(
            message.text,
            "Shop Production · AdministratorAccess has the same named profile, shop-prod."
        );
        assert_eq!((message.level, message.stays), (Level::Information, false));
        assert_eq!(
            full_name(&add("CI User", SessionKind::IamUser { mfa_device: None })),
            "CI User"
        );
    }

    #[test]
    fn names_a_few() {
        assert_eq!(names(&["A"]), "A");
        assert_eq!(names(&["A", "B"]), "A and B");
        assert_eq!(names(&["A", "B", "C"]), "A, B and C");
        assert_eq!(names(&["A", "B", "C", "D"]), "4 sessions");
        assert_eq!(names(&[]), "0 sessions");
    }

    #[test]
    fn counts_sessions() {
        assert_eq!(sessions(1, "active "), "1 active session");
        assert_eq!(sessions(2, ""), "2 sessions");
    }
}
