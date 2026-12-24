//! Options: the default region and the named profiles. Everything applies at once (006,
//! contracts/window.md).

use std::collections::HashMap;

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::select::{SearchableVec, SelectEvent};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{StyledExt as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Render, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use paguri_core::profile::ProfileName;
use paguri_core::session::State;
use paguri_service::Command;

use crate::assets::{Icon, icon};
use crate::fields::{Regions, below, field, fixed, name_input, region_list, regions};
use crate::messages::{full_name, sessions};
use crate::theme::{self, TextSize as _, color};
use crate::widgets::{button, on_click, pressable};
use crate::window::{Agree, MainWindow};

/// Both tabs are as high, so that Done stays where it is.
const HEIGHT: Pixels = px(340.);
/// What the dialog has above and below them, and the window around it.
const AROUND: Pixels = px(200.);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    General,
    Profiles,
}

pub struct Options {
    view: Entity<MainWindow>,
    tab: Tab,
    region: Entity<Regions>,
    name: Entity<InputState>,
    /// The profile whose name is in the field. None: the field is for a new one.
    renaming: Option<ProfileName>,
    wrong: Option<SharedString>,
    list: ScrollHandle,
    /// Of the line of each profile, to see which one has the focus.
    lines: HashMap<ProfileName, FocusHandle>,
    in_line: Option<usize>,
    _changes: [Subscription; 3],
}

impl Options {
    fn new(
        view: Entity<MainWindow>,
        region: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let region = regions(region, window, cx);
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Add a new named profile"));
        let changes = [
            cx.observe(&view, |_, _, cx| cx.notify()),
            cx.subscribe(&region, Self::on_region),
            cx.subscribe_in(&name, window, |this, _, event, window, cx| match event {
                InputEvent::Change => {
                    this.wrong = None;
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.submit(window, cx),
                _ => {}
            }),
        ];
        Self {
            view,
            tab: Tab::General,
            region,
            name,
            renaming: None,
            wrong: None,
            list: ScrollHandle::new(),
            lines: HashMap::new(),
            in_line: None,
            _changes: changes,
        }
    }

    fn on_region(
        &mut self,
        _: Entity<Regions>,
        event: &SelectEvent<SearchableVec<SharedString>>,
        cx: &mut Context<Self>,
    ) {
        let SelectEvent::Confirm(Some(region)) = event else {
            return;
        };
        let view = self.view.read(cx);
        let now = view.snapshot.as_ref().map(|s| s.default_region.as_str());
        if now != Some(region) {
            view.send(Command::SetDefaultRegion(region.to_string()));
        }
    }

    /// Adds the profile in the field, or gives another one this name.
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = self.view.read(cx);
        let command = match ProfileName::new(self.name.read(cx).value().trim()) {
            Err(error) => Err(format!("{error}.")),
            Ok(name) if self.renaming.as_ref() == Some(&name) => Ok(None),
            Ok(name) if view.profiles().contains(&name) => {
                Err("There is a profile with this name.".into())
            }
            Ok(to) => Ok(Some(match self.renaming.clone() {
                Some(from) => Command::RenameProfile { from, to },
                None => Command::AddProfile(to),
            })),
        };
        match command {
            Ok(command) => {
                if let Some(command) = command {
                    view.send(command);
                }
                self.back_to_adding(window, cx);
            }
            Err(wrong) => {
                self.wrong = Some(wrong.into());
                self.name.update(cx, |name, cx| name.focus(window, cx));
                cx.notify();
            }
        }
    }

    fn rename(&mut self, profile: ProfileName, window: &mut Window, cx: &mut Context<Self>) {
        self.name.update(cx, |name, cx| {
            name.set_value(profile.to_string(), window, cx);
            name.focus(window, cx);
        });
        self.renaming = Some(profile);
        self.wrong = None;
        cx.notify();
    }

    fn back_to_adding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.renaming = None;
        self.wrong = None;
        self.name.update(cx, |name, cx| {
            name.set_value("", window, cx);
            name.focus(window, cx);
        });
        cx.notify();
    }

    fn ask_to_delete(&mut self, profile: ProfileName, window: &mut Window, cx: &mut Context<Self>) {
        // Gets the focus back; the button that has it now goes with its line.
        self.back_to_adding(window, cx);
        self.view.update(cx, |view, cx| {
            let all = view.snapshot.iter().flat_map(|s| &s.sessions);
            let of_profile = all.filter(|(s, _)| s.profile == profile);
            let runs = of_profile
                .clone()
                .any(|(_, state)| *state != State::Inactive);
            let names: Vec<_> = of_profile.map(|(s, _)| full_name(s)).collect();
            let title = format!("Delete {profile}?").into();
            let content = move || goes_back(&names, runs);
            let command = Command::DeleteProfile(profile);
            view.ask(title, Agree::Delete, content, command, window, cx);
        });
    }

    fn general(&self) -> AnyElement {
        let heading = |name: &'static str| {
            div()
                .mb(px(8.))
                .font_semibold()
                .text_color(color(theme::BRIGHT))
                .child(name)
        };
        let region = region_list(&self.region, "AWS Region", false);
        div()
            .id("general-lines")
            .size_full()
            .overflow_y_scroll()
            .child(heading("Default Region"))
            .child(field(
                "AWS Region",
                region,
                None,
                Some("For new sessions. Those you have keep theirs."),
            ))
            .child(heading("AWS Credential Generation"))
            .child(field(
                "Method",
                fixed("credential-file-method"),
                None,
                Some("Works with every tool that reads the AWS files."),
            ))
            .child(heading("Color Theme"))
            .child(field("Color", fixed("One Dark Pro"), None, None))
            .into_any_element()
    }

    fn profiles(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let options = cx.entity();
        let profiles = self.view.read(cx).profiles();
        if self
            .renaming
            .as_ref()
            .is_some_and(|p| !profiles.contains(p))
        {
            self.renaming = None;
        }
        self.lines.retain(|profile, _| profiles.contains(profile));
        for profile in &profiles {
            let lines = self.lines.entry(profile.clone());
            lines.or_insert_with(|| cx.focus_handle());
        }
        let has_focus = |p: &ProfileName| self.lines[p].contains_focused(window, cx);
        let in_line = profiles.iter().position(has_focus);
        if let Some(line) = in_line.filter(|_| in_line != self.in_line) {
            self.list.scroll_to_item(line);
        }
        self.in_line = in_line;

        let (name, shown) = match self.renaming {
            Some(_) => ("Rename", Icon::Check),
            None => ("Add", Icon::Add),
        };
        let press = {
            let options = options.clone();
            on_click(move |window, cx| options.update(cx, |o, cx| o.submit(window, cx)))
        };
        let submit = pressable("submit-name", name, press)
            .size(px(30.))
            .justify_center()
            .rounded(px(6.))
            .bg(color(theme::ELEVATED))
            .border_color(color(theme::BORDER_STRONG))
            .focus_visible(|s| s.border_color(color(theme::PRIMARY)))
            .hover(|s| s.opacity(0.9))
            .tooltip(move |window, cx| Tooltip::new(name).build(window, cx))
            .child(icon(shown, 16., theme::BRIGHT))
            .test_support();
        let label = match self.renaming {
            Some(_) => "New name",
            None => "Add a new named profile",
        };
        let view = self.view.read(cx);
        let count = |profile: &ProfileName| {
            let all = view.snapshot.iter().flat_map(|s| &s.sessions);
            all.filter(|(s, _)| s.profile == *profile).count()
        };
        let number = profiles.len();
        let lines = profiles.into_iter().enumerate().map(|(n, profile)| {
            let act =
                |what: &str,
                 id: &'static str,
                 shown: Icon,
                 f: fn(&mut Self, ProfileName, &mut Window, &mut Context<Self>)| {
                    let name = SharedString::from(format!("{what} {profile}"));
                    let (options, profile) = (options.clone(), profile.clone());
                    let press = on_click(move |window, cx| {
                        options.update(cx, |o, cx| f(o, profile.clone(), window, cx));
                    });
                    pressable((id, n), name.clone(), press)
                        .size(px(24.))
                        .justify_center()
                        .rounded(px(5.))
                        .hover(|s| s.bg(color(theme::BORDER_STRONG)))
                        .tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx))
                        .child(icon(shown, 15., theme::MUTED))
                        .test_support()
                };
            let own = !profile.is_default();
            div()
                .id(("profile", n))
                .track_focus(&self.lines[&profile])
                .h(px(38.))
                .flex_shrink_0()
                .pl(px(12.))
                .pr(px(if own { 6. } else { 12. }))
                .flex()
                .items_center()
                .gap(px(2.))
                .when(n + 1 < number, |d| {
                    d.border_b_1().border_color(color(theme::BORDER))
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_family(theme::MONO)
                        .text_px(12.)
                        .text_color(color(theme::BRIGHT))
                        .child(profile.to_string()),
                )
                .child(
                    div()
                        .mr(px(if own { 5. } else { 0. }))
                        .text_px(12.)
                        .text_color(color(theme::MUTED))
                        .child(sessions(count(&profile), "")),
                )
                .when(own, |d| {
                    d.child(act("Rename", "rename", Icon::Edit, Self::rename))
                        .child(act("Delete", "remove", Icon::Trash, Self::ask_to_delete))
                })
        });
        let list = div()
            .id("profiles")
            .mt(px(14.))
            .flex_initial()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .track_scroll(&self.list)
            .rounded(px(6.))
            .border_1()
            .border_color(color(theme::BORDER_STRONG))
            .bg(color(theme::ELEVATED))
            .children(lines);
        let wrong = self.wrong.clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .child(name_input(&self.name, label, wrong.is_some(), cx)),
                    )
                    .child(submit),
            )
            .children(wrong.map(|wrong| below(wrong, theme::RED)))
            .child(list)
            .into_any_element()
    }

    fn tab(&self, tab: Tab, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (id, name, shown) = match tab {
            Tab::General => ("general", "General", Icon::Settings),
            Tab::Profiles => ("profiles-tab", "Profiles", Icon::Account),
        };
        let current = self.tab == tab;
        let token = if current { theme::BRIGHT } else { theme::MUTED };
        let options = cx.entity();
        let press = on_click(move |_, cx| {
            options.update(cx, |o, cx| {
                o.tab = tab;
                cx.notify();
            });
        });
        pressable(id, name, press)
            .role(Role::Tab)
            .aria_selected(current)
            .w(px(74.))
            .h(px(52.))
            .flex_col()
            .justify_center()
            .gap(px(5.))
            .rounded(px(6.))
            .text_px(11.5)
            .text_color(color(token))
            .when(current, |d| d.bg(color(theme::CURRENT)))
            .hover(|s| s.text_color(color(theme::BRIGHT)))
            .child(icon(shown, 18., token))
            .child(name)
            .test_support()
    }
}

/// The sessions of a profile that is deleted.
fn goes_back(names: &[String], runs: bool) -> AnyElement {
    if names.is_empty() {
        return "No session uses it.".into_any_element();
    }
    let names = names.iter().cloned();
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .child("These sessions go back to default:")
        .child(
            div()
                .id("go-back")
                .max_h(px(160.))
                .overflow_y_scroll()
                .line_height(px(20.))
                .text_color(color(theme::BRIGHT))
                .children(names.map(|name| div().truncate().child(name))),
        )
        .when(runs, |d| d.child("The active one restarts."))
        .into_any_element()
}

impl Render for Options {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = match self.tab {
            Tab::General => self.general(),
            Tab::Profiles => self.profiles(window, cx),
        };
        let done = on_click(|window, cx| window.close_dialog(cx));
        div()
            .id("options-dialog")
            .key_context("Options")
            .child(
                div()
                    .id("tabs")
                    .role(Role::TabList)
                    // From edge to edge of the dialog.
                    .mx(px(-16.))
                    .h(px(76.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(14.))
                    .bg(color(theme::PANEL))
                    .border_t_1()
                    .border_b_1()
                    .border_color(color(theme::BORDER))
                    .child(self.tab(Tab::General, cx))
                    .child(self.tab(Tab::Profiles, cx)),
            )
            .child(
                div()
                    .h(HEIGHT.min(window.viewport_size().height - AROUND))
                    .pt(px(20.))
                    .px(px(4.))
                    .pb(px(12.))
                    .child(shown),
            )
            .child(
                div()
                    .flex()
                    .px(px(4.))
                    .child(button("done", "Done", None, true, done).test_support()),
            )
            .test_support()
    }
}

impl MainWindow {
    pub(crate) fn open_options(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        let region = snapshot.default_region.clone();
        self.close_menu(window, cx);
        let view = cx.entity();
        let options = cx.new(|cx| Options::new(view, &region, window, cx));
        window.open_dialog(cx, move |dialog, _, _| {
            let escape = options.clone();
            dialog
                // Plain text, or the dialog has no name for a screen reader.
                .title("Options")
                .text_color(color(theme::BRIGHT))
                .w(px(460.))
                .on_cancel(move |_, window, cx| {
                    let renames = escape.read(cx).renaming.is_some();
                    if renames {
                        escape.update(cx, |o, cx| o.back_to_adding(window, cx));
                    }
                    !renames
                })
                .child(options.clone())
        });
    }
}
