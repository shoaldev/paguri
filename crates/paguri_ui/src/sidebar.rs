//! The sidebar: which sessions the table shows, and the integrations.

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, px,
};
use paguri_core::list::Section;

use crate::assets::{Icon, aws, icon};
use crate::theme::{self, TextSize as _, color};
use crate::widgets::{icon_button, on_click, pressable};
use crate::window::MainWindow;

impl MainWindow {
    pub(crate) fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let snapshot = self.snapshot.as_ref();
        let integrations = snapshot.map_or(&[][..], |s| &s.integrations);
        let integrations: Vec<_> = integrations
            .iter()
            .map(|i| integration(i.id().number(), i.alias.clone().into()))
            .collect();
        div()
            .id("sidebar-lines")
            .w(theme::SIDEBAR)
            .h_full()
            .flex_shrink_0()
            .overflow_y_scroll()
            .pt(px(10.))
            .pb(px(10.))
            .bg(color(theme::PANEL))
            .border_r_1()
            .border_color(color(theme::BORDER))
            .child(self.section("all-sessions", "All Sessions", Icon::List, Section::All, cx))
            .child(self.section("pinned", "Pinned", Icon::Pin, Section::Pinned, cx))
            .child(heading("Integrations").child(icon_button(
                "add-integration-small",
                "Add Integration",
                Icon::Add,
                14.,
                None,
            )))
            .children(integrations)
            .child(
                line(pressable("add-integration", "Add Integration", None))
                    .text_color(color(theme::MUTED))
                    .child(icon(Icon::Add, 16., theme::MUTED))
                    .child("Add Integration"),
            )
            .child(heading("Saved segments").child(icon_button(
                "segments",
                "Saved segments",
                Icon::ChevronUp,
                14.,
                None,
            )))
    }

    fn section(
        &self,
        id: &'static str,
        name: &'static str,
        shown: Icon,
        section: Section,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let current = self.section == section;
        let text = if current {
            theme::BRIGHT
        } else {
            theme::FOREGROUND
        };
        let view = cx.entity();
        let press = on_click(move |_, cx| view.update(cx, |v, cx| v.show(section, cx)));
        line(pressable(id, name, press))
            .aria_selected(current)
            .text_color(color(text))
            .hover(|s| s.bg(color(theme::ELEVATED)))
            .when(current, |d| d.bg(color(theme::CURRENT)))
            .child(icon(shown, 16., text))
            .child(name)
            .test_support()
    }
}

fn line(line: gpui_kit::Stateful<gpui_kit::Div>) -> gpui_kit::Stateful<gpui_kit::Div> {
    line.h(px(30.))
        .mx(px(6.))
        .px(px(9.))
        .gap(px(8.))
        .rounded(px(5.))
        .overflow_hidden()
        .whitespace_nowrap()
}

fn heading(name: &'static str) -> gpui_kit::Div {
    div()
        .h(px(30.))
        .mt(px(12.))
        .pl(px(16.))
        .pr(px(7.))
        .flex()
        .items_center()
        .justify_between()
        .text_px(12.)
        .text_color(color(theme::MUTED))
        .child(name)
}

/// 005 adds whether the person is signed in, and what can be done with it.
fn integration(number: u64, alias: SharedString) -> impl IntoElement {
    let id = ElementId::from(("integration", number));
    line(div().id(id).flex().items_center())
        .child(div().ml(px(-3.)).flex_shrink_0().child(aws(22.)))
        .child(div().truncate().child(alias))
        .test_support()
}
