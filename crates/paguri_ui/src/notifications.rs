//! What the system shows (005, research R10; 008, R9). The window says the same, since the system may
//! show nothing: no permission, or on macOS no app bundle.

use gpui_kit::{App, SystemNotification, SystemNotificationAction, SystemNotificationResponse};

use crate::messages::ENTER_CODE;

const LOG_IN: &str = "log-in";
const LATER: &str = "later";
const TAG: &str = "login-";

/// One for each integration, address, IAM User or session at a time.
fn tag(number: u64) -> String {
    format!("{TAG}{number}")
}

fn action(id: &'static str, label: &'static str) -> SystemNotificationAction {
    SystemNotificationAction {
        id: id.into(),
        label: label.into(),
    }
}

fn send(number: u64, title: &str, text: &str, actions: Vec<SystemNotificationAction>, cx: &App) {
    cx.show_system_notification(SystemNotification {
        tag: tag(number).into(),
        title: title.to_owned().into(),
        body: text.to_owned().into(),
        actions,
    });
}

pub fn show(number: u64, title: &str, text: &str, cx: &App) {
    send(number, title, text, Vec::new(), cx);
}

/// `later`: sessions still work.
pub fn log_in(number: u64, title: &str, text: &str, later: bool, cx: &App) {
    let mut actions = vec![action(LOG_IN, "Log in")];
    if later {
        actions.push(action(LATER, "Later"));
    }
    send(number, title, text, actions, cx);
}

pub fn enter_code(number: u64, title: &str, text: &str, cx: &App) {
    let actions = vec![action(LOG_IN, ENTER_CODE), action(LATER, "Later")];
    send(number, title, text, actions, cx);
}

pub fn take_back(number: u64, cx: &App) {
    cx.dismiss_system_notification(&tag(number)).detach();
}

/// Its number, and whether the person wants to log in or enter the code. None if nothing is wanted.
pub fn answer(response: &SystemNotificationResponse) -> Option<(u64, bool)> {
    let number = response.tag.strip_prefix(TAG)?.parse().ok()?;
    let action = response.action_id.as_deref();
    (action != Some(LATER)).then_some((number, action == Some(LOG_IN)))
}
