//! The sidebar: which sessions the table shows, and the integrations.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ElementExt as _, Icon as MenuIcon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ClickEvent, Context, ElementId, Entity, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Pixels, Point, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, px,
};
use paguri_core::integration::{Integration, IntegrationId};
use paguri_core::list::{Filter, Section, Segment};
use paguri_service::{Command, Link};

use crate::assets::{Icon, aws, icon};
use crate::theme::{self, TextSize as _, color};
use crate::widgets::{icon_button, on_click, pressable, turning};
use crate::window::{Agree, MainWindow, OpenMenu, question};

impl MainWindow {
    pub(crate) fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let snapshot = self.snapshot.as_ref();
        let integrations = snapshot.map_or(&[][..], |s| &s.integrations);
        let integrations: Vec<_> = integrations
            .iter()
            .map(|(i, link)| self.integration(i, *link, cx))
            .collect();
        let unfolded = self.layout.segments;
        let segments = self.segments().iter().filter(|_| unfolded).enumerate();
        let segments: Vec<_> = segments.map(|(n, s)| self.segment(n, s, cx)).collect();
        let view = cx.entity();
        let fold = on_click(move |window, cx| view.update(cx, |v, cx| v.fold_segments(window, cx)));
        let view = cx.entity();
        let add = move || {
            let view = view.clone();
            on_click(move |window, cx| view.update(cx, |v, cx| v.open_form(None, window, cx)))
        };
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
                add(),
            )))
            .children(integrations)
            .child(
                line(pressable("add-integration", "Add Integration", add()))
                    .text_color(color(theme::MUTED))
                    .hover(|s| s.bg(color(theme::ELEVATED)))
                    .child(icon(Icon::Add, 16., theme::MUTED))
                    .child("Add Integration")
                    .test_support(),
            )
            .child(heading("Saved segments").child(icon_button(
                "segments",
                if unfolded {
                    "Hide segments"
                } else {
                    "Show segments"
                },
                if unfolded {
                    Icon::ChevronUp
                } else {
                    Icon::ChevronDown
                },
                14.,
                fold,
            )))
            .children(segments)
    }

    fn segment(
        &self,
        n: usize,
        segment: &Segment,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let current = self.is_shown(segment);
        let text = if current {
            theme::BRIGHT
        } else {
            theme::FOREGROUND
        };
        let name = SharedString::from(&segment.name);
        let (view, filter) = (cx.entity(), segment.filter.clone());
        let press = on_click(move |_, cx| {
            view.update(cx, |v, cx| v.show_segment(filter.clone(), cx));
        });
        let open = || {
            let (view, segment) = (cx.entity(), segment.clone());
            move |at, window: &mut Window, cx: &mut App| {
                view.update(cx, |v, cx| v.open_segment_menu(&segment, at, window, cx));
            }
        };
        let (right, key) = (open(), open());
        let place = Rc::new(Cell::new(Point::default()));
        let below = place.clone();
        line(pressable(("segment", n), name.clone(), press))
            .key_context("Segment")
            .aria_selected(current)
            .text_color(color(text))
            .hover(|s| s.bg(color(theme::ELEVATED)))
            .when(current, |d| d.bg(color(theme::CURRENT)))
            .on_prepaint(move |bounds, _, _| place.set(bounds.bottom_left()))
            .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                right(event.position, window, cx);
            })
            .on_action(move |_: &OpenMenu, window, cx| key(below.get(), window, cx))
            .child(icon(Icon::Tag, 16., text))
            .child(div().truncate().child(name))
            .test_support()
    }

    fn open_segment_menu(
        &mut self,
        segment: &Segment,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (view, segment) = (cx.entity(), segment.clone());
        let popup = PopupMenu::build(window, cx, |menu, _, _| {
            let delete = PopupMenuItem::new("Delete")
                .icon(MenuIcon::new(Icon::Trash).size(px(16.)))
                .on_click(move |_, _, cx| {
                    view.update(cx, |v, cx| {
                        if v.is_shown(&segment) {
                            v.set_filter(Filter::default(), cx);
                        }
                        v.send(Command::DeleteSegment(segment.name.clone()));
                    });
                });
            menu.min_w(px(150.)).item(delete)
        });
        // The line may go.
        self.show_menu(popup, at, self.focus.clone(), window, cx);
    }

    fn section(
        &self,
        id: &'static str,
        name: &'static str,
        shown: Icon,
        section: Section,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        // A segment that is shown is marked instead.
        let current = self.section == section && !self.segments().iter().any(|s| self.is_shown(s));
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

    fn integration(
        &self,
        integration: &Integration,
        link: Link,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let id = integration.id();
        let state = match link {
            Link::LoggedOut => "logged out",
            Link::LoggedIn => "logged in",
            Link::Busy => "busy",
        };
        let name = SharedString::from(format!("{}, {state}", integration.alias));
        let dot = div()
            .absolute()
            .right(px(-3.))
            .bottom(px(1.))
            .size(px(10.))
            .rounded_full()
            .border_1()
            .border_color(color(theme::PANEL));
        let dot = match link {
            Link::LoggedIn => dot.bg(color(theme::GREEN)),
            Link::LoggedOut => dot.bg(color(theme::PANEL)).child(
                div()
                    .size_full()
                    .rounded_full()
                    .border_1()
                    .border_color(color(theme::MUTED)),
            ),
            Link::Busy => {
                dot.bg(color(theme::PANEL))
                    .child(turning(Icon::Loading, 8., theme::PRIMARY))
            }
        };
        let open = |view: Entity<Self>| {
            move |at, window: &mut Window, cx: &mut App| {
                view.update(cx, |v, cx| v.open_integration_menu(id, at, window, cx));
            }
        };
        let (press, right, key) = (open(cx.entity()), open(cx.entity()), open(cx.entity()));
        let press = Box::new(
            move |event: &ClickEvent, window: &mut Window, cx: &mut App| {
                press(event.position(), window, cx);
            },
        );
        let place = Rc::new(Cell::new(Point::default()));
        let below = place.clone();
        let tip = name.clone();
        line(pressable(
            ElementId::from(("integration", id.number())),
            name,
            Some(press),
        ))
        .key_context("Integration")
        .hover(|s| s.bg(color(theme::ELEVATED)))
        .on_prepaint(move |bounds, _, _| place.set(bounds.bottom_left()))
        .on_mouse_down(MouseButton::Right, move |event, window, cx| {
            right(event.position, window, cx);
        })
        .on_action(move |_: &OpenMenu, window, cx| key(below.get(), window, cx))
        // It would lie on the menu.
        .when(self.menu.is_none(), |line| {
            line.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        })
        .child(
            div()
                .relative()
                .ml(px(-3.))
                .flex_shrink_0()
                .child(aws(22.))
                .child(dot),
        )
        .child(
            div()
                .truncate()
                .child(SharedString::from(&integration.alias)),
        )
        .test_support()
    }

    fn open_integration_menu(
        &mut self,
        id: IntegrationId,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((_, link)) = self.integration_of(id) else {
            return;
        };
        let busy = *link == Link::Busy;
        let view = cx.entity();
        let popup = PopupMenu::build(window, cx, |menu, _, _| {
            let item =
                |name: &'static str,
                 shown: Icon,
                 f: fn(&mut Self, IntegrationId, &mut Window, &mut Context<Self>)| {
                    let view = view.clone();
                    PopupMenuItem::new(name)
                        .icon(MenuIcon::new(shown).size(px(16.)))
                        .on_click(move |_, window, cx| {
                            view.update(cx, |v, cx| f(v, id, window, cx));
                        })
                };
            let sync = item("Sync", Icon::Sync, |v, id, _, _| v.send(Command::Sync(id)));
            menu.min_w(px(180.))
                .item(sync.disabled(busy))
                .item(item("Edit", Icon::Edit, |v, id, window, cx| {
                    let integration = v.integration_of(id).map(|(i, _)| i.clone());
                    if integration.is_some() {
                        v.open_form(integration, window, cx);
                    }
                }))
                .item(item("Logout", Icon::SignOut, |v, id, _, _| {
                    v.send(Command::LogOut(id));
                }))
                .separator()
                .item(item("Delete", Icon::Trash, Self::ask_to_delete_integration))
        });
        let back = window.focused(cx).unwrap_or_else(|| self.focus.clone());
        self.show_menu(popup, at, back, window, cx);
    }

    fn ask_to_delete_integration(
        &mut self,
        id: IntegrationId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((integration, _)) = self.integration_of(id) else {
            return;
        };
        let title = format!("Delete {}?", integration.alias);
        let all = self.snapshot.iter().flat_map(|s| &s.sessions);
        let text = match all.filter(|(s, _)| s.integration() == Some(id)).count() {
            0 => "You are logged out.".to_owned(),
            1 => "Its session goes too, and you are logged out.".to_owned(),
            n => format!("Its {n} sessions go too, and you are logged out."),
        };
        let command = Command::DeleteIntegration(id);
        let chained = self.names_of(|s| s.starts_from(id));
        let text = match chained.is_empty() {
            true => text,
            false => format!("{text} These sessions start from them and go too:"),
        };
        let text = question(text.into(), chained);
        self.ask(title.into(), Agree::Delete, text, command, window, cx);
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
