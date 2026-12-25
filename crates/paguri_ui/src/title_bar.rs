//! The top bar: the mark, the search and what concerns all sessions.

use gpui_kit::component::StyledExt as _;
use gpui_kit::component::TitleBar;
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _, Window, div, px,
};

use paguri_service::Link;

use crate::assets::{Icon, icon, mark};
use crate::theme::{self, color};
use crate::widgets::{divider, icon_button, icon_button_with, on_click, turning};
use crate::window::{CloseWindow, MainWindow};

/// Whether the system's own buttons lie over the left of the bar.
const BUTTONS_AT_THE_LEFT: bool = cfg!(target_os = "macos");

impl MainWindow {
    pub(crate) fn title_bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let left = if BUTTONS_AT_THE_LEFT && !window.is_fullscreen() {
            px(80.)
        } else {
            px(14.)
        };
        TitleBar::new()
            .h(theme::BAR)
            .pl(left)
            .bg(color(theme::PANEL))
            // On Linux the bar has a button of its own, which does not ask whether it may.
            .on_close_window(|_, window, cx| window.dispatch_action(Box::new(CloseWindow), cx))
            .child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .child(self.name(left, cx))
                    .child(self.tools(cx)),
            )
    }

    /// Above the sidebar and as wide; without the sidebar only as wide as it needs.
    fn name(&self, left: gpui_kit::Pixels, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.layout.sidebar;
        let view = cx.entity();
        let name = if shown {
            "Hide sidebar"
        } else {
            "Show sidebar"
        };
        div()
            .h_full()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(14.))
            .pr(px(8.))
            .when(shown, |d| {
                d.w(theme::SIDEBAR - left)
                    .border_r_1()
                    .border_color(color(theme::BORDER))
            })
            .child(mark(20.))
            .child(
                div()
                    .flex_1()
                    .font_semibold()
                    .text_color(color(theme::BRIGHT))
                    .child("Paguri"),
            )
            .child(icon_button(
                "sidebar",
                name,
                Icon::Sidebar,
                16.,
                on_click(move |window, cx| view.update(cx, |v, cx| v.toggle_sidebar(window, cx))),
            ))
    }

    fn tools(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        let options =
            on_click(move |window, cx| view.update(cx, |v, cx| v.open_options(window, cx)));
        // Without a service there is nothing to choose.
        let options = options.filter(|_| self.snapshot.is_some());
        let view = cx.entity();
        let add = on_click(move |window, cx| {
            view.update(cx, |v, cx| v.open_session_form(None, window, cx));
        });
        let add = add.filter(|_| self.snapshot.is_some());
        div()
            .h_full()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(10.))
            .child(icon_button(
                "add-session",
                "Add Session",
                Icon::Add,
                18.,
                add,
            ))
            .child(div().flex_1())
            .child(self.filter_button(cx))
            .child(self.search_field(cx))
            .child(self.sync_button(cx))
            .child(div().flex_1())
            .child(icon_button(
                "options",
                "Options",
                Icon::Settings,
                16.,
                options,
            ))
            .when(!BUTTONS_AT_THE_LEFT, |d| d.child(divider()))
    }

    /// Blue while the filters leave something out, also when their row is hidden.
    fn filter_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let there = self.snapshot.as_ref();
        let there = there.is_some_and(|s| !s.sessions.is_empty());
        let view = cx.entity();
        let press = on_click(move |window, cx| {
            view.update(cx, |v, cx| v.toggle_filters(window, cx));
        });
        let token = if self.filter.is_empty() {
            theme::MUTED
        } else {
            theme::PRIMARY
        };
        let shown = icon(Icon::Filter, 16., token);
        icon_button_with("filter", "Filter", shown, press.filter(|_| there))
    }

    /// For every integration, also those that are logged out.
    fn sync_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let links = self.snapshot.as_ref().map_or(&[][..], |s| &s.integrations);
        let busy = links.iter().any(|(_, link)| *link == Link::Busy);
        let shown = if busy {
            turning(Icon::Sync, 16., theme::MUTED).into_any_element()
        } else {
            icon(Icon::Sync, 16., theme::MUTED).into_any_element()
        };
        let view = cx.entity();
        let press = on_click(move |_, cx| view.read(cx).sync_all());
        icon_button_with("sync", "Sync", shown, press.filter(|_| !links.is_empty()))
    }

    fn search_field(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let name = "Search session";
        let input = Input::new(&self.search)
            .aria_label(name)
            .h(px(30.))
            .bg(color(theme::SUNKEN))
            .text_color(color(theme::BRIGHT))
            .prefix(icon(Icon::Search, 14., theme::MUTED));
        // The placeholder of the component would be at the left.
        let empty = self.search.read(cx).value().is_empty();
        let placeholder = div()
            .absolute()
            .inset_0()
            .pl(px(30.))
            .pr(px(10.))
            .flex()
            .items_center()
            .justify_center()
            .text_color(color(theme::MUTED))
            .child(name);
        div()
            .id("search")
            .key_context("Search")
            .relative()
            .w(px(320.))
            .child(input)
            .when(empty, |d| d.child(placeholder))
    }
}
