//! The code of an MFA device, while sessions wait for it (007, contracts/window.md).

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div, px,
};
use paguri_core::session::SessionId;
use paguri_service::{AskedCode, Command};

use crate::assets::Icon;
use crate::fields::{below, input};
use crate::theme::{self, TextSize as _, color};
use crate::widgets::{button, on_click, quiet_button, turning};
use crate::window::MainWindow;

const DIGITS: usize = 6;

pub struct MfaCode {
    view: Entity<MainWindow>,
    asked: AskedCode,
    alias: SharedString,
    code: Entity<InputState>,
    cancel: FocusHandle,
    confirm: FocusHandle,
    _change: Subscription,
}

impl MfaCode {
    fn new(
        view: Entity<MainWindow>,
        asked: AskedCode,
        alias: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let digits = |text: &str| text.len() <= DIGITS && text.chars().all(|c| c.is_ascii_digit());
        let code = cx.new(|cx| InputState::new(window, cx).validate(move |text, _| digits(text)));
        let change = cx.subscribe(&code, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        Self {
            view,
            asked,
            alias,
            code,
            cancel: cx.focus_handle().tab_stop(true),
            confirm: cx.focus_handle().tab_stop(true),
            _change: change,
        }
    }

    fn follow(&mut self, asked: AskedCode, window: &mut Window, cx: &mut Context<Self>) {
        if asked.refused > self.asked.refused {
            self.code.update(cx, |code, cx| {
                code.set_value("", window, cx);
                code.focus(window, cx);
            });
        }
        self.asked = asked;
        cx.notify();
    }

    fn complete(&self, cx: &App) -> bool {
        !self.asked.checking && self.code.read(cx).value().len() == DIGITS
    }

    #[cfg(test)]
    pub(crate) fn typed(&self, cx: &App) -> SharedString {
        self.code.read(cx).value()
    }

    fn submit(&self, cx: &App) {
        if self.complete(cx) {
            self.view.read(cx).send(Command::ConfirmCode {
                session: self.asked.session,
                code: self.code.read(cx).value().to_string().into(),
            });
        }
    }
}

impl Render for MfaCode {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.asked.checking;
        let (dialog, view) = (cx.entity(), self.view.clone());
        let confirm = on_click(move |_, cx| dialog.read(cx).submit(cx));
        let confirm = confirm.filter(|_| self.complete(cx));
        let cancel = on_click(move |_, cx| view.read(cx).send(Command::CancelCode));
        let wrong = match self.asked.refused {
            0 => None,
            1 => Some("MFA code is not valid. Wait for the next one."),
            _ => Some(
                "MFA code is not valid. Wait for the next one. Check the Mfa Device of the \
                 session.",
            ),
        };
        div()
            .id("mfa-code")
            .flex()
            .flex_col()
            .child(
                div()
                    .mb(px(16.))
                    .text_color(color(theme::MUTED))
                    .child(format!(
                        "Insert the code from your device for {}.",
                        self.alias
                    )),
            )
            .child(
                input(&self.code, "MFA code", wrong.is_some())
                    .h(px(36.))
                    .font_family(theme::MONO)
                    .text_px(17.)
                    .disabled(busy),
            )
            .children(wrong.map(|wrong| {
                let said = below(wrong.into(), theme::RED);
                div()
                    .id("wrong-code")
                    .aria_label(wrong)
                    .child(said)
                    .test_support()
            }))
            .child(
                div()
                    .mt(px(20.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        button("confirm", "Confirm", None, true, confirm)
                            .when(busy, |b| {
                                b.child(turning(Icon::Loading, 14., theme::SUNKEN))
                            })
                            .test_support()
                            .track_focus(&self.confirm),
                    )
                    .child(
                        quiet_button("cancel", "Cancel", cancel)
                            .test_support()
                            .track_focus(&self.cancel),
                    ),
            )
            .test_support()
    }
}

impl MainWindow {
    /// The dialog is there while a code is asked for, but not beside a login: that one comes first.
    pub(crate) fn follow_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let snapshot = self.snapshot.as_ref();
        let asked = snapshot.and_then(|s| s.code);
        let logs_in = snapshot.is_some_and(|s| s.login.is_some() || s.window.is_some());
        let shown = self.mfa_code.as_ref();
        let shown: Option<SessionId> = shown.map(|(_, d)| d.read(cx).asked.session);
        if let (Some(asked), Some((_, dialog))) = (asked, &self.mfa_code)
            && shown == Some(asked.session)
        {
            return dialog.update(cx, |d, cx| d.follow(asked, window, cx));
        }
        if let Some((id, _)) = self.mfa_code.take() {
            window.close_dialog_by_id(id, cx);
        }
        let Some(asked) = asked.filter(|_| !logs_in) else {
            return;
        };
        let Some((user, _)) = self.session(asked.session) else {
            return;
        };
        let alias = SharedString::from(&user.alias);
        self.close_menu(window, cx);
        let view = cx.entity();
        let dialog = cx.new(|cx| MfaCode::new(view.clone(), asked, alias, window, cx));
        let content = dialog.clone();
        let id = window.open_dialog(cx, move |shown, _, _| {
            let (on_enter, on_escape) = (view.clone(), view.clone());
            let dialog = content.clone();
            shown
                // Plain text, or the dialog has no name for a screen reader.
                .title("MFA code")
                .text_color(color(theme::BRIGHT))
                .w(px(400.))
                .close_button(false)
                .overlay_closable(false)
                .on_ok(move |_, window, cx| {
                    let dialog = dialog.read(cx);
                    if dialog.cancel.is_focused(window) {
                        on_enter.read(cx).send(Command::CancelCode);
                    } else {
                        dialog.submit(cx);
                    }
                    false
                })
                // It goes when the service has cancelled.
                .on_cancel(move |_, _, cx| {
                    on_escape.read(cx).send(Command::CancelCode);
                    false
                })
                .child(content.clone())
        });
        let field = dialog.read(cx).code.focus_handle(cx);
        window.focus(&field, cx);
        self.mfa_code = Some((id, dialog));
    }
}
