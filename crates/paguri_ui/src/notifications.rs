//! What the system shows about a login that ends (005, research R10). The window says the same, since
//! the system may show nothing: no permission, or on macOS no app bundle.

use gpui_kit::{App, SystemNotification, SystemNotificationAction, WeakEntity, Window};
use paguri_core::address::AddressId;
use paguri_core::integration::IntegrationId;
use paguri_core::session::SessionId;

use crate::messages::{ENTER_CODE, Message, names, sessions};
use crate::window::MainWindow;

const LOG_IN: &str = "log-in";
const LATER: &str = "later";
const TAG: &str = "login-";

/// One for each integration, address or IAM User at a time.
fn tag(number: u64) -> String {
    format!("{TAG}{number}")
}

fn action(id: &'static str, label: &'static str) -> SystemNotificationAction {
    SystemNotificationAction {
        id: id.into(),
        label: label.into(),
    }
}

pub fn login_ends(id: IntegrationId, alias: &str, time: &str, active: usize, cx: &App) {
    cx.show_system_notification(SystemNotification {
        tag: tag(id.number()).into(),
        title: format!("{alias}: login ends at {time}").into(),
        body: format!("{} will stop.", sessions(active, "active ")).into(),
        actions: vec![action(LOG_IN, "Log in"), action(LATER, "Later")],
    });
}

pub fn login_ended(id: IntegrationId, alias: &str, stopped: &[&str], cx: &App) {
    let who = names(stopped);
    cx.show_system_notification(SystemNotification {
        tag: tag(id.number()).into(),
        title: format!("{alias}: login ended").into(),
        body: format!("{who} stopped.").into(),
        actions: vec![action(LOG_IN, "Log in")],
    });
}

/// Says the same as the message.
pub fn login_needed(id: AddressId, message: &Message, cx: &App) {
    cx.show_system_notification(SystemNotification {
        tag: tag(id.number()).into(),
        title: message.title.clone().into(),
        body: message.text.clone().into(),
        actions: vec![action(LOG_IN, "Log in"), action(LATER, "Later")],
    });
}

/// Says the same as the message.
pub fn code_needed(id: SessionId, message: &Message, cx: &App) {
    cx.show_system_notification(SystemNotification {
        tag: tag(id.number()).into(),
        title: message.title.clone().into(),
        body: message.text.clone().into(),
        actions: vec![action(LOG_IN, ENTER_CODE), action(LATER, "Later")],
    });
}

pub fn take_back(number: u64, cx: &App) {
    cx.dismiss_system_notification(&tag(number)).detach();
}

/// A click brings the window to the front; Log in also logs in, Enter code asks for it.
pub fn listen(view: WeakEntity<MainWindow>, window: &Window, cx: &App) {
    let handle = window.window_handle();
    cx.on_system_notification_response(move |response, cx| {
        let number = response.tag.strip_prefix(TAG).and_then(|n| n.parse().ok());
        let action = response.action_id.as_deref();
        let Some(number) = number.filter(|_| action != Some(LATER)) else {
            return;
        };
        let _ = handle.update(cx, |_, window, cx| {
            cx.activate(true);
            window.activate_window();
            if action == Some(LOG_IN) {
                let _ = view.update(cx, |view, _| view.log_in(number));
            }
        });
    });
}
