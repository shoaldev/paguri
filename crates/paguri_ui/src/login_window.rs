//! While the person logs in on the page of their company (012, contracts/window.md).

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{App, Context, InteractiveElement as _, ParentElement as _, Styled as _, Window};
use gpui_kit::{div, px};
use paguri_service::Command;

use crate::assets::Icon;
use crate::integration_form::waiting;
use crate::theme;
use crate::widgets::{button, on_click, quiet_button, turning};
use crate::window::MainWindow;

impl MainWindow {
    fn gets_login(&self) -> bool {
        let window = self.snapshot.as_ref().and_then(|s| s.window);
        window.is_some_and(|w| w.getting)
    }

    /// The dialog is there while a browser window is, and until Paguri has the login.
    pub(crate) fn follow_login_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let address = self.snapshot.as_ref().and_then(|s| s.window);
        let address = address.map(|w| w.address);
        if self.login_window.as_ref().map(|(_, address)| *address) == address {
            return;
        }
        if let Some((id, _)) = self.login_window.take() {
            window.close_dialog_by_id(id, cx);
        }
        let Some(address) = address else {
            return;
        };
        self.close_menu(window, cx);
        let view = cx.entity();
        let [go_on, show, cancel] = [(); 3].map(|()| cx.focus_handle().tab_stop(true));
        let first = go_on.clone();
        let id = window.open_dialog(cx, move |dialog, _, cx| {
            let busy = view.read(cx).gets_login();
            let send = |command: Command| {
                let view = view.clone();
                move |cx: &mut App| view.read(cx).send(command.clone())
            };
            let to_go_on = send(Command::ContinueLogIn);
            let to_show = send(Command::ShowLogInWindow);
            let to_cancel = send(Command::CancelLogIn);
            let (on_escape, on_enter) = (to_cancel.clone(), to_cancel.clone());
            let presses = [
                (go_on.clone(), to_go_on.clone()),
                (show.clone(), to_show.clone()),
            ];
            let cancel_focused = cancel.clone();
            let press = on_click(move |_, cx| to_go_on(cx));
            let text = if busy {
                "Paguri gets the login from the browser."
            } else {
                "Sign in to your company there. The window then closes by itself. If it stays at \
                 the page of AWS, choose Continue."
            };
            let buttons = div()
                .mt(px(4.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    button("continue", "Continue", None, true, press.filter(|_| !busy))
                        .when(busy, |b| {
                            b.child(turning(Icon::Loading, 14., theme::SUNKEN))
                        })
                        .test_support()
                        .track_focus(&go_on),
                )
                .when(!busy, |d| {
                    let press = on_click(move |_, cx| to_show(cx));
                    let shown = Some(Icon::Browser);
                    d.child(
                        button("show-window", "Show the window", shown, false, press)
                            .test_support()
                            .track_focus(&show),
                    )
                })
                .child(
                    quiet_button("cancel", "Cancel", on_click(move |_, cx| to_cancel(cx)))
                        .test_support()
                        .track_focus(&cancel),
                );
            dialog
                .w(px(432.))
                .close_button(false)
                .overlay_closable(false)
                .on_ok(move |_, window, cx| {
                    if cancel_focused.is_focused(window) {
                        on_enter(cx);
                    }
                    let pressed = presses.iter().find(|(focus, _)| focus.is_focused(window));
                    if let Some((_, press)) = pressed.filter(|_| !busy) {
                        press(cx);
                    }
                    false
                })
                // It goes when the service has cancelled.
                .on_cancel(move |_, _, cx| {
                    on_escape(cx);
                    false
                })
                .child(waiting(
                    "Finish the login in the browser window",
                    text,
                    None,
                    buttons,
                ))
        });
        window.focus(&first, cx);
        self.login_window = Some((id, address));
    }
}
