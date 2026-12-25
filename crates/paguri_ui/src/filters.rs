//! The filters above the table, and the segments they are saved as (010, contracts/window.md).

use std::collections::BTreeSet;

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    ClickEvent, Context, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point,
    SharedString, Styled as _, Window, div, px,
};
use paguri_core::list::{Filter, Provider, Section, Segment};
use paguri_core::profile::ProfileName;
use paguri_service::Command;

use crate::assets::{Icon, icon};
use crate::fields::input;
use crate::theme::{self, TextSize as _, color};
use crate::widgets::{button, on_click, pressable, quiet_button};
use crate::window::MainWindow;

/// What a filter looks at.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Provider,
    Profile,
    Region,
    Integration,
}

impl Kind {
    const ALL: [Self; 4] = [
        Self::Provider,
        Self::Profile,
        Self::Region,
        Self::Integration,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Provider => "Provider",
            Self::Profile => "Profile",
            Self::Region => "Region",
            Self::Integration => "Integration",
        }
    }

    fn chosen(self, filter: &Filter) -> usize {
        match self {
            Self::Provider => filter.providers.len(),
            Self::Profile => filter.profiles.len(),
            Self::Region => filter.regions.len(),
            Self::Integration => filter.integrations.len(),
        }
    }
}

/// A line of the menu of a filter: its name, whether it is chosen, and the filter after a click.
struct Line(SharedString, bool, Filter);

fn line<T: Ord + Clone>(
    filter: &Filter,
    name: impl Into<SharedString>,
    value: T,
    values: fn(&mut Filter) -> &mut BTreeSet<T>,
) -> Line {
    let mut after = filter.clone();
    let chosen = values(&mut after).remove(&value);
    if !chosen {
        values(&mut after).insert(value);
    }
    Line(name.into(), chosen, after)
}

impl MainWindow {
    pub(crate) fn toggle_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filters_shown = !self.filters_shown;
        if !self.filters_shown {
            // What had the focus may be gone.
            self.focus_table(window, cx);
        }
        cx.notify();
    }

    pub(crate) fn set_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.filter = filter;
        self.refresh(cx);
    }

    /// Whether the list shows this segment.
    pub(crate) fn is_shown(&self, segment: &Segment) -> bool {
        self.section == Section::All && self.filter == segment.filter
    }

    pub(crate) fn segments(&self) -> &[Segment] {
        self.snapshot.as_ref().map_or(&[], |s| &s.segments)
    }

    pub(crate) fn show_segment(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.section = Section::All;
        self.set_filter(filter, cx);
    }

    /// The filter of the segment does not stay behind.
    pub(crate) fn leave_segment(&mut self) {
        if self.segments().iter().any(|s| self.is_shown(s)) {
            self.filter = Filter::default();
        }
    }

    pub(crate) fn save_segment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.segment_name.read(cx).value().trim().to_owned();
        if name.is_empty() || self.filter.is_empty() {
            return;
        }
        self.send(Command::SaveSegment {
            name,
            filter: self.filter.clone(),
        });
        self.section = Section::All;
        self.segment_name
            .update(cx, |field, cx| field.set_value("", window, cx));
        self.refresh(cx);
    }

    /// The row above the table.
    pub(crate) fn filters(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let chips = Kind::ALL.map(|kind| {
            let number = kind.chosen(&self.filter);
            let text = SharedString::from(match number {
                0 => kind.name().to_owned(),
                n => format!("{} · {n}", kind.name()),
            });
            let view = cx.entity();
            let open = Box::new(
                move |event: &ClickEvent, window: &mut Window, cx: &mut gpui_kit::App| {
                    let at = event.position();
                    view.update(cx, |v, cx| v.open_filter(kind, at, window, cx));
                },
            );
            pressable(
                ("filter-by", kind as usize),
                format!("Filter by {text}"),
                Some(open),
            )
            .h(px(28.))
            .px(px(12.))
            .gap(px(6.))
            .rounded(px(6.))
            .bg(color(theme::ELEVATED))
            .border_color(color(theme::BORDER_STRONG))
            .hover(|s| s.opacity(0.9))
            .text_px(12.)
            .font_medium()
            .text_color(color(theme::BRIGHT))
            .child(text)
            .child(icon(Icon::ChevronDown, 12., theme::MUTED))
            .test_support()
        });
        let set = !self.filter.is_empty();
        let view = cx.entity();
        let reset = on_click(move |_, cx| {
            view.update(cx, |v, cx| v.set_filter(Filter::default(), cx));
        });
        let named = !self.segment_name.read(cx).value().trim().is_empty();
        let view = cx.entity();
        let save = on_click(move |window, cx| view.update(cx, |v, cx| v.save_segment(window, cx)));
        div()
            .flex_shrink_0()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .px(px(16.))
            .py(px(10.))
            .border_b_1()
            .border_color(color(theme::BORDER))
            .children(chips)
            .when(set, |d| {
                d.child(quiet_button("reset-filters", "Reset", reset).test_support())
            })
            .child(div().flex_1())
            .child(
                div()
                    .w(px(150.))
                    .child(input(&self.segment_name, "Segment name", false)),
            )
            .child(
                button(
                    "save-segment",
                    "Save segment",
                    None,
                    true,
                    save.filter(|_| set && named),
                )
                .test_support(),
            )
    }

    /// Also what is chosen and gone: it can be turned off.
    fn lines(&self, kind: Kind) -> Vec<Line> {
        let filter = &self.filter;
        let Some(snapshot) = &self.snapshot else {
            return Vec::new();
        };
        match kind {
            Kind::Provider => {
                let all = Provider::ALL.into_iter();
                all.map(|p| line(filter, p.name(), p, |f| &mut f.providers))
                    .collect()
            }
            Kind::Profile => {
                let mut all = self.profiles();
                let gone = filter.profiles.iter().filter(|p| !all.contains(p));
                let gone: Vec<ProfileName> = gone.cloned().collect();
                all.extend(gone);
                all.into_iter()
                    .map(|p| line(filter, p.to_string(), p, |f| &mut f.profiles))
                    .collect()
            }
            Kind::Region => {
                let used = snapshot.sessions.iter().map(|(s, _)| s.region.clone());
                let all: BTreeSet<_> = used.chain(filter.regions.iter().cloned()).collect();
                all.into_iter()
                    .map(|r| line(filter, r.clone(), r, |f| &mut f.regions))
                    .collect()
            }
            Kind::Integration => {
                let all = snapshot.integrations.iter();
                let all = all.map(|(i, _)| (i.id(), i.alias.clone()));
                let is_gone = |id: &&_| self.integration_of(**id).is_none();
                let gone = filter.integrations.iter().filter(is_gone);
                all.chain(gone.map(|id| (*id, "Removed integration".into())))
                    .map(|(id, name)| line(filter, name, id, |f| &mut f.integrations))
                    .collect()
            }
        }
    }

    fn open_filter(
        &mut self,
        kind: Kind,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let lines = self.lines(kind);
        let view = cx.entity();
        let popup = PopupMenu::build(window, cx, |menu, _, _| {
            let menu = menu.min_w(px(180.)).max_h(px(320.)).scrollable(true);
            if lines.is_empty() {
                let nothing = PopupMenuItem::new("Nothing to choose from");
                return menu.item(nothing.disabled(true));
            }
            lines.into_iter().fold(menu, |menu, line| {
                let Line(name, chosen, after) = line;
                let view = view.clone();
                let item = PopupMenuItem::new(name).checked(chosen);
                menu.item(item.on_click(move |_, _, cx| {
                    view.update(cx, |v, cx| v.set_filter(after.clone(), cx));
                }))
            })
        });
        let back = window.focused(cx).unwrap_or_else(|| self.focus.clone());
        self.show_menu(popup, at, back, window, cx);
    }
}
