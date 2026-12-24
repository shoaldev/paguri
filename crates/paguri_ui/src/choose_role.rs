//! The login does not include the role of the session: choose one that it does (012,
//! contracts/window.md).

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Render, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledText, TextRun, Window, div, font, px,
};
use paguri_core::list::Column;
use paguri_core::session::{LoginRole, SessionId, account_of, role_name};
use paguri_service::Command;

use crate::assets::{Icon, icon};
use crate::theme::{self, TextSize as _, color};
use crate::widgets::{button, on_click, quiet_button};
use crate::window::MainWindow;

struct ChooseRole {
    view: Entity<MainWindow>,
    session: SessionId,
    /// The one it has.
    role: String,
    roles: Vec<LoginRole>,
    chosen: usize,
    list: ScrollHandle,
    focus: FocusHandle,
    cancel: FocusHandle,
    submit: FocusHandle,
}

impl ChooseRole {
    fn choose(&mut self, row: usize, cx: &mut Context<Self>) {
        self.chosen = row;
        self.list.scroll_to_item(row);
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let last = self.roles.len() - 1;
        let row = match event.keystroke.key.as_str() {
            "up" => self.chosen.saturating_sub(1),
            "down" => last.min(self.chosen + 1),
            "home" => 0,
            "end" => last,
            _ => return,
        };
        cx.stop_propagation();
        self.choose(row, cx);
    }

    fn submit(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.view.read(cx).send(Command::UseRole {
            session: self.session,
            role: self.roles[self.chosen].clone(),
        });
        window.close_dialog(cx);
    }

    fn sentence(&self) -> StyledText {
        let before = "Your login does not include the role ";
        let after = " of this session. It includes:";
        let run = |text: &str, family, token| TextRun {
            len: text.len(),
            font: font(family),
            color: color(token),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        StyledText::new(format!("{before}{}{after}", self.role)).with_runs(vec![
            run(before, theme::SANS, theme::MUTED),
            run(&self.role, theme::MONO, theme::BRIGHT),
            run(after, theme::SANS, theme::MUTED),
        ])
    }

    fn line(&self, row: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let role = &self.roles[row];
        let name = SharedString::from(role_name(&role.role_arn).to_owned());
        let account = account_of(&role.role_arn).unwrap_or_default().to_owned();
        let chosen = row == self.chosen;
        div()
            .id(("role", row))
            .role(Role::ListBoxOption)
            .aria_label(format!("{name}, {account}"))
            .aria_selected(chosen)
            .h(px(40.))
            .flex_shrink_0()
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(5.))
            .cursor_pointer()
            .when(chosen, |d| d.bg(color(theme::BORDER_STRONG)))
            .when(!chosen, |d| d.hover(|s| s.bg(color(theme::CURRENT))))
            .on_click(cx.listener(move |this, _, _, cx| this.choose(row, cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .line_height(px(16.))
                            .text_color(color(theme::BRIGHT))
                            .child(name),
                    )
                    .child(
                        div()
                            .mt(px(2.))
                            .font_family(theme::MONO)
                            .text_px(11.)
                            .line_height(px(14.))
                            .text_color(color(theme::MUTED))
                            .child(account),
                    ),
            )
            .when(chosen, |d| d.child(icon(Icon::Check, 16., theme::PRIMARY)))
            .test_support()
    }
}

impl Render for ChooseRole {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dialog = cx.entity();
        let submit = on_click(move |window, cx| dialog.update(cx, |d, cx| d.submit(window, cx)));
        let close = on_click(|window, cx| window.close_dialog(cx));
        let lines = (0..self.roles.len()).map(|row| self.line(row, cx));
        let lines: Vec<_> = lines.collect();
        div()
            .id("choose-role")
            .mt(px(8.))
            .flex()
            .flex_col()
            .child(
                div()
                    .mb(px(12.))
                    .line_height(px(20.))
                    .child(self.sentence()),
            )
            .child(
                div()
                    .id("roles")
                    .role(Role::ListBox)
                    .aria_label("Roles")
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(Self::on_key))
                    .max_h(px(240.))
                    .flex()
                    .flex_col()
                    .overflow_y_scroll()
                    .track_scroll(&self.list)
                    .rounded(px(6.))
                    .border_1()
                    .border_color(gpui_kit::transparent_black())
                    .focus_visible(|s| s.border_color(color(theme::PRIMARY)))
                    .children(lines),
            )
            .child(
                div()
                    .mt(px(20.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        button("use-role", "Use this role", None, true, submit)
                            .test_support()
                            .track_focus(&self.submit),
                    )
                    .child(
                        quiet_button("cancel", "Cancel", close)
                            .test_support()
                            .track_focus(&self.cancel),
                    ),
            )
            .test_support()
    }
}

impl MainWindow {
    pub(crate) fn choose_role(
        &mut self,
        session: SessionId,
        roles: Vec<LoginRole>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((of_session, _)) = self.session(session).filter(|_| !roles.is_empty()) else {
            return;
        };
        let role = Column::Role.text(of_session).to_owned();
        self.close_question(session, window, cx);
        self.close_menu(window, cx);
        let view = cx.entity();
        let dialog = cx.new(|cx| ChooseRole {
            view,
            session,
            role,
            roles,
            chosen: 0,
            list: ScrollHandle::new(),
            focus: cx.focus_handle().tab_stop(true),
            cancel: cx.focus_handle().tab_stop(true),
            submit: cx.focus_handle().tab_stop(true),
        });
        let first = dialog.read(cx).focus.clone();
        let id = window.open_dialog(cx, move |shown, _, _| {
            let content = dialog.clone();
            shown
                // Plain text, or the dialog has no name for a screen reader.
                .title("Choose another role")
                .text_color(color(theme::BRIGHT))
                .w(px(432.))
                .overlay_closable(false)
                .on_ok(move |_, window, cx| {
                    if content.read(cx).cancel.is_focused(window) {
                        window.close_dialog(cx);
                    } else {
                        content.update(cx, |d, cx| d.submit(window, cx));
                    }
                    false
                })
                .child(dialog.clone())
        });
        window.focus(&first, cx);
        self.questions.insert(session, id);
    }
}
