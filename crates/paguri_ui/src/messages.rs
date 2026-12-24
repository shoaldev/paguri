//! What went wrong, in words that say what to do (004, contracts/window.md, Messages).

use std::time::SystemTime;

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::{
    App, InteractiveElement as _, IntoElement as _, ParentElement as _, Styled as _, WeakEntity,
    Window, div, px,
};
use jiff::ZonedDateTime;
use paguri_core::address::AddressId;
use paguri_core::integration::IntegrationId;
use paguri_core::list::Column;
use paguri_core::profile::ProfileName;
use paguri_core::session::Session;
use paguri_service::{AwsError as Aws, Error, Kind, Step};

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
    /// Offers to log in: the number of the integration or the address.
    pub log_in: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Error,
    Warning,
    Information,
}

impl Message {
    /// An error stays.
    fn new(level: Level, title: String, text: impl Into<String>) -> Self {
        Self {
            level,
            stays: level == Level::Error,
            title,
            text: text.into(),
            log_in: None,
        }
    }

    fn with_log_in(mut self, number: u64) -> Self {
        self.stays = true;
        self.log_in = Some(number);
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

pub fn login_ends(id: IntegrationId, alias: &str, time: &str, active: usize) -> Message {
    let title = titled(Some(alias), &format!("login ends at {time}"));
    let text = format!("{} will stop.", sessions(active, "active "));
    Message::new(Level::Warning, title, text).with_log_in(id.number())
}

pub fn login_ended(id: IntegrationId, alias: &str, stopped: usize) -> Message {
    let text = format!(
        "{} stopped. Start one to log in again.",
        sessions(stopped, "")
    );
    Message::new(Level::Warning, titled(Some(alias), "login ended"), text).with_log_in(id.number())
}

/// The company wants the person before the keys end.
pub fn login_needed(id: AddressId, active: &[&str], ends_at: SystemTime) -> Message {
    let work = if active.len() == 1 { "works" } else { "work" };
    let text = format!("{} {work} until {}.", names(active), local_time(ends_at));
    let title = "Your company wants you to log in again".into();
    Message::new(Level::Warning, title, text).with_log_in(id.number())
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
pub fn failed(alias: Option<&str>, renewing: bool, error: &Error) -> Message {
    let later = "The session works until its keys end. Paguri keeps trying.";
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
        (_, Kind::AccessDenied) => (
            true,
            "access denied",
            "AWS refused the role. It may have been removed; sync to update the list.".into(),
        ),
        (_, Kind::NoNetwork) if renewing => (false, "no connection to AWS", later.into()),
        (_, Kind::NoNetwork) => (
            true,
            "no connection to AWS",
            "Check the network and the proxy, then start the session again.".into(),
        ),
        (_, Kind::SlowedDown) if renewing => (false, "AWS is busy", later.into()),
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

/// Two sessions with one profile: the later one has it.
pub fn stopped_by_another(old: &Session, new: &Session, profile: &ProfileName) -> Message {
    Message::new(
        Level::Information,
        format!("{} stopped", full_name(old)),
        format!("{} has the same named profile, {profile}.", full_name(new)),
    )
}

/// With the role: sessions of one account have the same alias.
pub fn full_name(session: &Session) -> String {
    match Column::Role.text(session) {
        "" => session.alias.clone(),
        role => format!("{} · {role}", session.alias),
    }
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

/// At the bottom right, in place of an older one about the same thing. `about` is the number of a
/// session or an integration, which are never the same, or 0.
pub fn show(
    message: Message,
    about: u64,
    view: WeakEntity<MainWindow>,
    window: &mut Window,
    cx: &mut App,
) {
    let (shown, edge) = match message.level {
        Level::Error => (Icon::Error, theme::RED),
        Level::Warning => (Icon::Warning, theme::YELLOW),
        Level::Information => (Icon::Info, theme::PRIMARY),
    };
    let note = Notification::new()
        .id1::<Message>(("message", about))
        .autohide(!message.stays)
        .p_0()
        .border_color(color(theme::BORDER_STRONG))
        .content(move |_, _, cx| {
            let note = cx.entity();
            let log_in = message.log_in.map(|number| {
                let (note, view) = (note.clone(), view.clone());
                let press = on_click(move |window, cx| {
                    let _ = view.update(cx, |v, _| v.log_in(number));
                    note.update(cx, |note, cx| note.dismiss(window, cx));
                });
                button("log-in-again", "Log in", None, false, press)
                    .mt(px(8.))
                    .test_support()
            });
            let close = move |_: &_, window: &mut Window, cx: &mut App| {
                note.update(cx, |note, cx| note.dismiss(window, cx));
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
                        .children(log_in.map(|button| div().flex().child(button))),
                )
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
    use paguri_core::session::SessionKind;
    use paguri_core::workspace::Workspace;

    fn starting(error: impl Into<Error>) -> Message {
        failed(Some("Shop"), false, &error.into())
    }

    fn renewing(error: impl Into<Error>) -> Message {
        failed(Some("Shop"), true, &error.into())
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
                renewing(Aws::NoNetwork),
                false,
                "no connection to AWS",
                "The session works until",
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
    fn without_a_session_the_title_stands_alone() {
        let message = failed(None, false, &Error::KeychainUnavailable);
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
        assert_eq!(full_name(&add("CI User", SessionKind::IamUser)), "CI User");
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
