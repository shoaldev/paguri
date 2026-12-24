//! What went wrong, in words that say what to do (004, contracts/window.md, Messages).

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::{
    App, InteractiveElement as _, IntoElement as _, ParentElement as _, Styled as _, Window, div,
    px,
};
use paguri_core::aws_files::Question;
use paguri_core::profile::ProfileName;
use paguri_core::session::SessionId;
use paguri_service::{Error, Kind};

use crate::assets::{Icon, icon};
use crate::theme::{self, TextSize as _, color};
use crate::widgets::pressable;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// An error stays until it is closed, a warning leaves by itself.
    pub error: bool,
    pub title: String,
    pub text: String,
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
        (_, Kind::NotSignedIn) => (
            false,
            "login ended",
            "Log in to the integration again, then start the session.".into(),
        ),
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
        (_, Kind::WrongInput | Kind::Unexpected) => (true, "something went wrong", sentence()),
    };
    Message {
        error: is_error,
        title: titled(alias, title),
        text,
    }
}

/// Until 006 asks whether to replace it (research R7).
pub fn in_use(alias: Option<&str>, profile: &ProfileName, question: &Question) -> Message {
    let files = question.files.iter().map(|f| f.path.display().to_string());
    let files = files.collect::<Vec<_>>().join(" and ");
    Message {
        error: true,
        title: titled(alias, &format!("the profile {profile} is in use")),
        text: format!(
            "It is in {files} and Paguri did not write it. Rename it there, or give the session \
             another profile."
        ),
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

/// At the bottom right, in place of an older one about the same session.
pub fn show(message: Message, session: Option<SessionId>, window: &mut Window, cx: &mut App) {
    let (shown, edge) = if message.error {
        (Icon::Error, theme::RED)
    } else {
        (Icon::Warning, theme::YELLOW)
    };
    let key = session.map_or(0, SessionId::number);
    let note = Notification::new()
        .id1::<Message>(("message", key))
        .autohide(!message.error)
        .p_0()
        .border_color(color(theme::BORDER_STRONG))
        .content(move |_, _, cx| {
            let note = cx.entity();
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
                        ),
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
    use paguri_aws::Error as Aws;
    use paguri_core::Error as Core;

    fn starting(error: impl Into<Error>) -> Message {
        failed(Some("Shop"), false, &error.into())
    }

    fn renewing(error: impl Into<Error>) -> Message {
        failed(Some("Shop"), true, &error.into())
    }

    #[test]
    fn names_the_session_and_what_to_do() {
        for (message, error, title, text) in [
            (starting(Aws::NotSignedIn), false, "login ended", "Log in"),
            (renewing(Aws::NotSignedIn), false, "login ended", "Log in"),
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
                starting(Core::WrongInput("No")),
                true,
                "something went wrong",
                "No.",
            ),
        ] {
            assert_eq!(message.error, error, "{message:?}");
            assert_eq!(message.title, format!("Shop: {title}"));
            assert!(message.text.starts_with(text), "{message:?}");
        }
    }

    #[test]
    fn without_a_session_the_title_stands_alone() {
        let message = failed(None, false, &Error::KeychainUnavailable);
        assert_eq!(message.title, "System vault is locked");
    }
}
