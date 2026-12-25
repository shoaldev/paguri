//! The bar at the bottom: what can be done with the selected session.

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::StyledExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _, div, px,
};
use paguri_core::session::{Session, State};
use paguri_service::Purpose;

use crate::assets::{Icon, icon};
use crate::theme::{self, color};
use crate::widgets::{divider, icon_button, icon_button_with, on_click, pressable, turning};
use crate::window::{MainWindow, pin_name, start_name};

impl MainWindow {
    pub(crate) fn action_bar(
        &self,
        session: &Session,
        state: State,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let id = session.id();
        let view = cx.entity();
        let act = |f: fn(
            &mut Self,
            paguri_core::session::SessionId,
            &mut gpui_kit::Window,
            &mut Context<Self>,
        )| {
            let view = view.clone();
            on_click(move |window, cx| view.update(cx, |v, cx| f(v, id, window, cx)))
        };
        let shown = if state == State::Inactive {
            Icon::Play
        } else {
            Icon::Stop
        };
        let opening = self.snapshot.as_ref();
        let opening = opening.is_some_and(|s| s.opening.contains(&id));
        let console = if opening {
            turning(Icon::Loading, 18., theme::MUTED).into_any_element()
        } else {
            icon(Icon::WebConsole, 18., theme::MUTED).into_any_element()
        };
        div()
            .id("action-bar")
            .h(theme::BAR)
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(8.))
            .pl(px(15.))
            .pr(px(11.))
            .bg(color(theme::PANEL))
            .border_t_1()
            .border_color(color(theme::BORDER))
            .child(
                pressable("start", start_name(state), act(|v, id, _, _| v.toggle(id)))
                    .gap(px(12.))
                    .pr(px(8.))
                    .rounded(px(14.))
                    .hover(|s| s.opacity(0.9))
                    .child(
                        div()
                            .size(px(28.))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(color(theme::GREEN))
                            .child(icon(shown, 15., theme::SUNKEN)),
                    )
                    .child(
                        div()
                            .font_semibold()
                            .text_color(color(theme::BRIGHT))
                            .child(start_name(state)),
                    )
                    .test_support(),
            )
            .child(div().flex_1())
            .when(session.has_console(), |d| {
                d.child(icon_button_with(
                    "web-console",
                    "Open Web Console",
                    console,
                    act(|v, id, _, _| v.console(id, Purpose::Open)),
                ))
            })
            .child(icon_button(
                "change-region",
                "Change Region",
                Icon::Globe,
                18.,
                act(Self::change_region),
            ))
            .child(icon_button(
                "change-profile",
                "Change Named Profile",
                Icon::Account,
                18.,
                act(Self::change_profile),
            ))
            .child(divider())
            .child(icon_button(
                "pin",
                pin_name(session),
                Icon::Pin,
                18.,
                act(|v, id, _, _| v.toggle_pin(id)),
            ))
            .when(session.integration().is_none(), |d| {
                let edit = act(|v, id, window, cx| v.open_session_form(Some(id), window, cx));
                d.child(icon_button("edit", "Edit Session", Icon::Edit, 18., edit))
            })
            .child(icon_button(
                "delete",
                "Delete Session",
                Icon::Trash,
                18.,
                act(Self::ask_to_delete),
            ))
            .test_support()
    }
}
