//! Options: the default region, how tools get the keys, the pages of companies and the named
//! profiles. Everything applies at once (006, 009 and 012, contracts/window.md).

use std::collections::HashMap;
use std::hash::Hash;

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::searchable_list::SearchableListItem;
use gpui_kit::component::select::{SearchableVec, Select, SelectEvent, SelectState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{IndexPath, StyledExt as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Div, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Render, Role, ScrollHandle, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use paguri_core::address::{Address, AddressId, clean_url};
use paguri_core::list::full_name;
use paguri_core::profile::ProfileName;
use paguri_core::session::State;
use paguri_core::workspace::{CONSOLE_HOURS, Method};
use paguri_service::{Check, Command, Link, Stage};

use crate::assets::{Icon, icon};
use crate::fields::{
    self, Named, Regions, below, field, fixed, name_input, name_list, region_list, regions,
};
use crate::messages::{RESTART, VERSION, local_time, sessions};
use crate::theme::{self, TextSize as _, color};
use crate::widgets::{OnClick, button, on_click, pressable};
use crate::window::{Agree, MainWindow};

/// All tabs are as high, so that Done stays where it is.
const HEIGHT: Pixels = px(530.);
/// What the dialog has above and below them, and the window around it.
const AROUND: Pixels = px(200.);

/// A line in the list of methods, with what it means.
#[derive(Clone)]
struct Way(Method);

impl Way {
    const ALL: [Self; 2] = [
        Self(Method::CredentialFile),
        Self(Method::CredentialProcess),
    ];

    fn name(&self) -> &'static str {
        match self.0 {
            Method::CredentialFile => "credential-file-method",
            Method::CredentialProcess => "credential-process-method",
        }
    }

    fn in_list(&self) -> &'static str {
        match self.0 {
            Method::CredentialFile => {
                "Short-lived keys in ~/.aws/credentials, renewed while the session is active. \
                 Default."
            }
            Method::CredentialProcess => self.chosen(),
        }
    }

    /// Below the field.
    fn chosen(&self) -> &'static str {
        match self.0 {
            Method::CredentialFile => "Works with every tool that reads the AWS files.",
            Method::CredentialProcess => {
                "No keys on disk: tools ask Paguri each time. Some older tools and containers \
                 cannot."
            }
        }
    }
}

impl SearchableListItem for Way {
    type Value = Method;

    fn title(&self) -> SharedString {
        self.name().into()
    }

    fn value(&self) -> &Method {
        &self.0
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        // The list takes the height of the first line for all, before it knows the width.
        div()
            .h(px(58.))
            .py(px(2.))
            .whitespace_normal()
            .child(
                div()
                    .line_height(px(20.))
                    .text_color(color(theme::BRIGHT))
                    .child(self.name()),
            )
            .child(
                div()
                    .text_px(12.)
                    .line_height(px(17.))
                    // The list allows one line.
                    .line_clamp(2)
                    .text_color(color(theme::MUTED))
                    .child(self.in_list()),
            )
    }
}

type Ways = SelectState<SearchableVec<Way>>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    General,
    Addresses,
    Profiles,
}

/// A field, and a list whose lines can be changed in it.
struct Names<K> {
    /// Says in the empty field what it is for.
    add: &'static str,
    field: Entity<InputState>,
    /// The line whose text is in the field. None: the field is for a new one.
    changing: Option<K>,
    wrong: Option<SharedString>,
    list: ScrollHandle,
    /// Of each line, to see which one has the focus.
    lines: HashMap<K, FocusHandle>,
    in_line: Option<usize>,
}

impl<K: Clone + Eq + Hash> Names<K> {
    fn new(add: &'static str, window: &mut Window, cx: &mut App) -> Self {
        Self {
            add,
            field: cx.new(|cx| InputState::new(window, cx).placeholder(add)),
            changing: None,
            wrong: None,
            list: ScrollHandle::new(),
            lines: HashMap::new(),
            in_line: None,
        }
    }

    fn change(&mut self, line: K, text: String, window: &mut Window, cx: &mut App) {
        self.field.update(cx, |field, cx| {
            field.set_value(text, window, cx);
            field.focus(window, cx);
        });
        self.changing = Some(line);
        self.wrong = None;
    }

    fn back_to_adding(&mut self, window: &mut Window, cx: &mut App) {
        self.changing = None;
        self.wrong = None;
        self.field.update(cx, |field, cx| {
            field.set_value("", window, cx);
            field.focus(window, cx);
        });
    }

    fn refuse(&mut self, wrong: String, window: &mut Window, cx: &mut App) {
        self.wrong = Some(wrong.into());
        self.field.update(cx, |field, cx| field.focus(window, cx));
    }

    /// Lines come and go; the one that has the focus is scrolled into view.
    fn follow(&mut self, now: &[K], window: &Window, cx: &mut App) {
        if self
            .changing
            .as_ref()
            .is_some_and(|line| !now.contains(line))
        {
            self.changing = None;
        }
        self.lines.retain(|line, _| now.contains(line));
        for line in now {
            let lines = self.lines.entry(line.clone());
            lines.or_insert_with(|| cx.focus_handle());
        }
        let has_focus = |line: &K| self.lines[line].contains_focused(window, cx);
        let in_line = now.iter().position(has_focus);
        if let Some(line) = in_line.filter(|_| in_line != self.in_line) {
            self.list.scroll_to_item(line);
        }
        self.in_line = in_line;
    }

    /// `change`: name of the button and label of the field while a line is changed.
    fn show(
        &self,
        id: &'static str,
        change: (&'static str, &'static str),
        lines: impl IntoIterator<Item = Stateful<Div>>,
        cx: &mut Context<Options>,
    ) -> AnyElement {
        let (name, shown, label) = match self.changing {
            Some(_) => (change.0, Icon::Check, change.1),
            None => ("Add", Icon::Add, self.add),
        };
        let options = cx.entity();
        let press = on_click(move |window, cx| options.update(cx, |o, cx| o.submit(window, cx)));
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
        let lines: Vec<_> = lines.into_iter().collect();
        let number = lines.len();
        let lines = lines.into_iter().enumerate().map(|(n, line)| {
            line.when(n + 1 < number, |d| {
                d.border_b_1().border_color(color(theme::BORDER))
            })
        });
        let list = div()
            .id(id)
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
                    .child(div().flex_1().min_w_0().child(name_input(
                        &self.field,
                        label,
                        wrong.is_some(),
                        cx,
                    )))
                    .child(submit),
            )
            .children(wrong.map(|wrong| below(wrong, theme::RED)))
            .when(number > 0, |d| d.child(list))
            .into_any_element()
    }
}

/// A button of a line. `n` is the number of the line.
fn act(
    id: &'static str,
    n: usize,
    name: String,
    shown: Icon,
    press: OnClick,
) -> impl IntoElement + use<> {
    let name = SharedString::from(name);
    pressable((id, n), name.clone(), press)
        .size(px(24.))
        .justify_center()
        .rounded(px(5.))
        .hover(|s| s.bg(color(theme::BORDER_STRONG)))
        .tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx))
        .child(icon(shown, 15., theme::MUTED))
        .test_support()
}

pub struct Options {
    view: Entity<MainWindow>,
    tab: Tab,
    region: Entity<Regions>,
    /// Shows what applies, not what waits for an answer.
    method: Entity<Ways>,
    /// Of a web console session.
    hours: Entity<fields::Names<u8>>,
    addresses: Names<AddressId>,
    profiles: Names<ProfileName>,
    _changes: [Subscription; 6],
}

impl Options {
    fn new(
        view: Entity<MainWindow>,
        region: &str,
        method: Method,
        hours: u8,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let region = regions(region, window, cx);
        let row = Way::ALL.iter().position(|way| way.0 == method);
        let row = row.map(|row| IndexPath::default().row(row));
        let ways = SearchableVec::new(Way::ALL.to_vec());
        let method = cx.new(|cx| SelectState::new(ways, row, window, cx));
        let all = CONSOLE_HOURS.map(|n| Named {
            title: format!("{n} hour{}", if n == 1 { "" } else { "s" }).into(),
            value: n,
        });
        let hours = fields::names(all.collect(), Some(&hours), false, window, cx);
        let addresses = Names::new("Add a new identity provider url", window, cx);
        let profiles = Names::new("Add a new named profile", window, cx);
        let on_field = |field, window: &mut Window, cx: &mut Context<Self>| {
            cx.subscribe_in(field, window, |this, _, event, window, cx| match event {
                InputEvent::Change => {
                    this.addresses.wrong = None;
                    this.profiles.wrong = None;
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.submit(window, cx),
                _ => {}
            })
        };
        let changes = [
            cx.observe_in(&view, window, |this, _, window, cx| {
                this.show_method(window, cx);
                cx.notify();
            }),
            cx.subscribe(&region, Self::on_region),
            cx.subscribe_in(&method, window, Self::on_method),
            cx.subscribe(&hours, |this, _, event, cx| {
                if let SelectEvent::Confirm(Some(hours)) = event {
                    this.view.read(cx).send(Command::SetConsoleHours(*hours));
                }
            }),
            on_field(&addresses.field, window, cx),
            on_field(&profiles.field, window, cx),
        ];
        Self {
            view,
            tab: Tab::General,
            region,
            method,
            hours,
            addresses,
            profiles,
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

    fn show_method(&self, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.view.read(cx).snapshot.as_ref().map(|s| s.method);
        if let Some(now) = now.filter(|now| self.method.read(cx).selected_value() != Some(now)) {
            self.method
                .update(cx, |list, cx| list.set_selected_value(&now, window, cx));
        }
    }

    fn on_method(
        &mut self,
        _: &Entity<Ways>,
        event: &SelectEvent<SearchableVec<Way>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let &SelectEvent::Confirm(Some(method)) = event else {
            return;
        };
        // Until the service has changed it.
        self.show_method(window, cx);
        self.view.update(cx, |view, cx| {
            let Some(snapshot) = view.snapshot.as_ref().filter(|s| s.method != method) else {
                return;
            };
            let run = snapshot.sessions.iter();
            let run = run.filter(|(_, state)| *state != State::Inactive);
            let names: Vec<_> = run.map(|(s, _)| full_name(s)).collect();
            let command = Command::SetMethod(method);
            if names.is_empty() {
                return view.send(command);
            }
            let content = move || listed("These sessions stop:", &names).into_any_element();
            let title = "Change the method?".into();
            view.ask(title, Agree::Change, content, command, window, cx);
        });
    }

    /// Adds what is in the field, or gives a line this text.
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let command = match self.tab {
            Tab::General => return,
            Tab::Addresses => self.address_command(cx),
            Tab::Profiles => self.profile_command(cx),
        };
        match command {
            Ok(command) => {
                if let Some(command) = command {
                    self.view.read(cx).send(command);
                }
                self.back_to_adding(window, cx);
            }
            Err(wrong) => {
                match self.tab {
                    Tab::Addresses => self.addresses.refuse(wrong, window, cx),
                    _ => self.profiles.refuse(wrong, window, cx),
                }
                cx.notify();
            }
        }
    }

    /// None when nothing changes.
    fn profile_command(&self, cx: &App) -> Result<Option<Command>, String> {
        let name = ProfileName::new(self.profiles.field.read(cx).value().trim());
        let to = name.map_err(|error| format!("{error}."))?;
        let changing = self.profiles.changing.clone();
        if changing.as_ref() == Some(&to) {
            return Ok(None);
        }
        if self.view.read(cx).profiles().contains(&to) {
            return Err("There is a profile with this name.".into());
        }
        Ok(Some(match changing {
            Some(from) => Command::RenameProfile { from, to },
            None => Command::AddProfile(to),
        }))
    }

    fn address_command(&self, cx: &App) -> Result<Option<Command>, String> {
        let url = clean_url(&self.addresses.field.read(cx).value());
        let url = url.map_err(|error| format!("{error}."))?;
        let changing = self.addresses.changing;
        let addresses = self.addresses(cx);
        if let Some((there, _)) = addresses.iter().find(|(a, _)| a.url() == url) {
            return if changing == Some(there.id()) {
                Ok(None)
            } else {
                Err("This address is there already.".into())
            };
        }
        Ok(Some(match changing {
            Some(address) => Command::EditAddress { address, url },
            None => Command::AddAddress(url),
        }))
    }

    fn addresses(&self, cx: &App) -> Vec<(Address, Link)> {
        let snapshot = self.view.read(cx).snapshot.as_ref();
        snapshot.map(|s| s.addresses.clone()).unwrap_or_default()
    }

    /// Whether the field is for changing a line.
    fn is_changing(&self) -> bool {
        match self.tab {
            Tab::General => false,
            Tab::Addresses => self.addresses.changing.is_some(),
            Tab::Profiles => self.profiles.changing.is_some(),
        }
    }

    fn back_to_adding(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.tab {
            Tab::General => {}
            Tab::Addresses => self.addresses.back_to_adding(window, cx),
            Tab::Profiles => self.profiles.back_to_adding(window, cx),
        }
        cx.notify();
    }

    fn rename(&mut self, profile: ProfileName, window: &mut Window, cx: &mut Context<Self>) {
        let name = profile.to_string();
        self.profiles.change(profile, name, window, cx);
        cx.notify();
    }

    fn edit(&mut self, address: Address, window: &mut Window, cx: &mut Context<Self>) {
        let url = address.url().to_owned();
        self.addresses.change(address.id(), url, window, cx);
        cx.notify();
    }

    fn log_out(&mut self, address: Address, window: &mut Window, cx: &mut Context<Self>) {
        // Gets the focus back, as below.
        self.back_to_adding(window, cx);
        self.view.update(cx, |view, cx| {
            let all = view.snapshot.iter().flat_map(|s| &s.sessions);
            let of_address = all.filter(|(s, _)| s.address() == Some(address.id()));
            let run = of_address.filter(|(_, state)| *state != State::Inactive);
            let names: Vec<_> = run.map(|(s, _)| full_name(s)).collect();
            let command = Command::LogOutOfAddress(address.id());
            if names.is_empty() {
                return view.send(command);
            }
            let content = move || {
                let text = "These sessions stop:";
                listed(text, &names).into_any_element()
            };
            let title = "Log out of this address?".into();
            view.ask(title, Agree::LogOut, content, command, window, cx);
        });
    }

    fn delete(&mut self, address: Address, window: &mut Window, cx: &mut Context<Self>) {
        // Gets the focus back, as below.
        self.back_to_adding(window, cx);
        self.view.update(cx, |view, cx| {
            let all = view.snapshot.iter().flat_map(|s| &s.sessions);
            let of_address = all.filter(|(s, _)| s.address() == Some(address.id()));
            let names: Vec<_> = of_address.map(|(s, _)| full_name(s)).collect();
            if !names.is_empty() {
                return in_use(names, window, cx);
            }
            let command = Command::DeleteAddress(address.id());
            let url = SharedString::from(address.url().to_owned());
            let content = move || {
                let url = div()
                    .font_family(theme::MONO)
                    .text_px(12.)
                    .line_height(px(18.))
                    .text_color(color(theme::BRIGHT))
                    .child(url.clone());
                url.into_any_element()
            };
            let title = "Delete this address?".into();
            view.ask(title, Agree::Delete, content, command, window, cx);
        });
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

    fn general(&self, cx: &App) -> AnyElement {
        let heading = |name: &'static str| {
            div()
                .mb(px(8.))
                .font_semibold()
                .text_color(color(theme::BRIGHT))
                .child(name)
        };
        let region = region_list(&self.region, "AWS Region", false);
        let method = self.method.read(cx).selected_value().copied();
        let list = Select::new(&self.method)
            .accessibility_label("Method")
            .menu_width(px(378.))
            .h(px(30.))
            .bg(color(theme::SUNKEN));
        // It would take all the height there is.
        let list = div().h(px(30.)).child(list);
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
                list,
                None,
                method.map(|method| Way(method).chosen()),
            ))
            .child(heading("Web Console"))
            .child(field(
                "Session duration",
                name_list(&self.hours, "Session duration", "", false),
                None,
                Some(
                    "If the role allows less, the console lasts as long as its keys. A chained \
                     session has one hour at most.",
                ),
            ))
            .child(heading("Updates"))
            .child(self.updates(cx))
            .child(heading("Color Theme"))
            .child(field("Color", fixed("One Dark Pro"), None, None))
            .into_any_element()
    }

    fn updates(&self, cx: &App) -> impl IntoElement + use<> {
        let snapshot = self.view.read(cx).snapshot.as_ref();
        let looks = snapshot.is_some_and(|s| s.looks_for_versions);
        let versions = snapshot.map(|s| &s.versions);
        let newer = versions.and_then(|v| v.newer.as_ref());
        let stage = newer.map(|n| &n.stage);
        let check = versions.and_then(|v| v.check);
        let label = if versions.is_some_and(|v| v.installs_itself) {
            "Install updates automatically"
        } else {
            "Check for a new version once a day"
        };
        let view = self.view.clone();
        let look = Checkbox::new("look-for-versions")
            .label(label)
            .checked(looks)
            .on_change(move |look, _, cx| {
                view.read(cx).send(Command::LookForVersions(*look));
            });
        let sends = |id, name, command: Command| {
            let view = self.view.clone();
            let press = on_click(move |_, cx| view.read(cx).send(command.clone()));
            button(id, name, None, false, press).test_support()
        };
        let restart = || {
            let view = self.view.clone();
            let press = on_click(move |window, cx| {
                view.update(cx, |v, cx| v.restart_to_update(window, cx));
            });
            button("restart-to-update", RESTART, None, true, press).test_support()
        };
        let page = || {
            let view = self.view.clone();
            let open = on_click(move |_, cx| view.update(cx, |v, cx| v.open_release_page(cx)));
            button("release-page", "What is new", None, false, open).test_support()
        };
        let busy = check == Some(Check::Asking) || stage == Some(&Stage::Downloading);
        div()
            .mb(px(16.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(look)
            .child(
                div()
                    .text_px(12.)
                    .text_color(color(theme::MUTED))
                    .child(match newer {
                        Some(newer) => about_newer(&newer.version, &newer.stage, looks),
                        None => format!("You have {VERSION}. {}", about_check(check)),
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .when(stage == Some(&Stage::Ready), |d| d.child(restart()))
                    .when(stage == Some(&Stage::Offered), |d| {
                        d.child(sends("download", "Download", Command::DownloadUpdate))
                    })
                    .when(check.is_some() && !busy, |d| {
                        d.child(sends("check-now", "Check now", Command::CheckForVersions))
                    })
                    .when(newer.is_some(), |d| {
                        let skip = sends("skip-version", "Skip this version", Command::SkipVersion);
                        d.child(page()).child(skip)
                    }),
            )
    }

    fn show_profiles(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let options = cx.entity();
        let profiles = self.view.read(cx).profiles();
        self.profiles.follow(&profiles, window, cx);
        let view = self.view.read(cx);
        let count = |profile: &ProfileName| {
            let all = view.snapshot.iter().flat_map(|s| &s.sessions);
            all.filter(|(s, _)| s.profile == *profile).count()
        };
        let lines = profiles.into_iter().enumerate().map(|(n, profile)| {
            let press = |f: fn(&mut Self, ProfileName, &mut Window, &mut Context<Self>)| {
                let (options, profile) = (options.clone(), profile.clone());
                on_click(move |window, cx| {
                    options.update(cx, |o, cx| f(o, profile.clone(), window, cx));
                })
            };
            let own = !profile.is_default();
            div()
                .id(("profile", n))
                .track_focus(&self.profiles.lines[&profile])
                .h(px(38.))
                .flex_shrink_0()
                .pl(px(12.))
                .pr(px(if own { 6. } else { 12. }))
                .flex()
                .items_center()
                .gap(px(2.))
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
                    let (rename, delete) = (press(Self::rename), press(Self::ask_to_delete));
                    let name = format!("Rename {profile}");
                    d.child(act("rename", n, name, Icon::Edit, rename))
                        .child(act(
                            "remove",
                            n,
                            format!("Delete {profile}"),
                            Icon::Trash,
                            delete,
                        ))
                })
        });
        let lines: Vec<_> = lines.collect();
        self.profiles
            .show("profiles", ("Rename", "New name"), lines, cx)
    }

    fn show_addresses(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let options = cx.entity();
        let addresses = self.addresses(cx);
        let ids: Vec<_> = addresses.iter().map(|(a, _)| a.id()).collect();
        self.addresses.follow(&ids, window, cx);
        let view = self.view.read(cx);
        let count = |id: AddressId| {
            let all = view.snapshot.iter().flat_map(|s| &s.sessions);
            all.filter(|(s, _)| s.address() == Some(id)).count()
        };
        let lines = addresses
            .into_iter()
            .enumerate()
            .map(|(n, (address, link))| {
                let press = |f: fn(&mut Self, Address, &mut Window, &mut Context<Self>)| {
                    let (options, address) = (options.clone(), address.clone());
                    on_click(move |window, cx| {
                        options.update(cx, |o, cx| f(o, address.clone(), window, cx));
                    })
                };
                let url = SharedString::from(address.url().to_owned());
                let whole = url.clone();
                let state = match link {
                    Link::LoggedIn => "Logged in",
                    Link::LoggedOut => "Logged out",
                    Link::Busy => "Busy",
                };
                let dot = div().size(px(8.)).flex_shrink_0().rounded_full();
                let dot = match link {
                    Link::LoggedIn => dot.bg(color(theme::GREEN)),
                    Link::Busy => dot.bg(color(theme::PRIMARY)),
                    Link::LoggedOut => dot.border_1().border_color(color(theme::MUTED)),
                };
                let (edit, delete) = (press(Self::edit), press(Self::delete));
                div()
                    .id(("address", n))
                    .track_focus(&self.addresses.lines[&address.id()])
                    .h(px(50.))
                    .flex_shrink_0()
                    .pl(px(12.))
                    .pr(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .mr(px(6.))
                            .child(
                                div()
                                    .id(("url", n))
                                    .truncate()
                                    .font_family(theme::MONO)
                                    .text_px(11.)
                                    .line_height(px(14.))
                                    .text_color(color(theme::BRIGHT))
                                    // The end tells the pages of one company apart.
                                    .tooltip(move |window, cx| {
                                        Tooltip::new(whole.clone()).build(window, cx)
                                    })
                                    .child(url.clone()),
                            )
                            .child(
                                div()
                                    .mt(px(4.))
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .text_px(11.5)
                                    .line_height(px(14.))
                                    .text_color(color(theme::MUTED))
                                    .child(dot)
                                    .child(format!(
                                        "{state} · {}",
                                        sessions(count(address.id()), "")
                                    )),
                            ),
                    )
                    .when(link == Link::LoggedIn, |d| {
                        let name = format!("Log out of {url}");
                        d.child(act("log-out", n, name, Icon::SignOut, press(Self::log_out)))
                    })
                    .child(act("edit", n, format!("Edit {url}"), Icon::Edit, edit))
                    .child(act(
                        "remove",
                        n,
                        format!("Delete {url}"),
                        Icon::Trash,
                        delete,
                    ))
            });
        let lines: Vec<_> = lines.collect();
        self.addresses
            .show("addresses", ("Save", "New address"), lines, cx)
    }

    fn tab(&self, tab: Tab, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (id, name, shown) = match tab {
            Tab::General => ("general", "General", Icon::Settings),
            Tab::Addresses => ("addresses-tab", "IdP Url", Icon::Link),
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
    listed("These sessions go back to default:", names)
        .when(runs, |d| d.child("The active one restarts."))
        .into_any_element()
}

/// `automatic`: Quit puts it in place too.
fn about_newer(version: &impl std::fmt::Display, stage: &Stage, automatic: bool) -> String {
    match stage {
        Stage::Out | Stage::Offered => format!("You have {VERSION}. {version} is out."),
        Stage::Downloading => format!("You have {VERSION}. {version} is being downloaded."),
        Stage::Ready if automatic => {
            format!("You have {VERSION}. {version} is installed when you quit Paguri.")
        }
        Stage::Ready => format!("You have {VERSION}. {version} is ready."),
        Stage::Failed(why) => format!("You have {VERSION}. {version} was not installed. {why}"),
    }
}

fn about_check(check: Option<Check>) -> String {
    match check {
        None | Some(Check::Never) => "The check asks GitHub and tells it nothing about you.".into(),
        Some(Check::Asking) => "Asking GitHub.".into(),
        Some(Check::Failed) => "GitHub could not be reached.".into(),
        Some(Check::Done(at)) => format!("GitHub had no newer one at {}.", local_time(at)),
    }
}

fn listed(text: &'static str, names: &[String]) -> Div {
    let names = names.iter().cloned();
    div().flex().flex_col().gap(px(8.)).child(text).child(
        div()
            .id("listed")
            .max_h(px(160.))
            .overflow_y_scroll()
            .line_height(px(20.))
            .text_color(color(theme::BRIGHT))
            .children(names.map(|name| div().truncate().child(name))),
    )
}

/// An address is deleted only when no session needs it.
fn in_use(names: Vec<String>, window: &mut Window, cx: &mut App) {
    let focus = cx.focus_handle().tab_stop(true);
    let first = focus.clone();
    window.open_dialog(cx, move |dialog, _, _| {
        let close = on_click(|window, cx| window.close_dialog(cx));
        let content = listed("Sessions use this address:", &names);
        dialog
            .title("This address is needed")
            .w(px(400.))
            .close_button(false)
            .on_ok(|_, window, cx| {
                window.close_dialog(cx);
                false
            })
            .child(content.text_color(color(theme::MUTED)))
            .footer(
                div().flex().justify_end().child(
                    button("close", "Close", None, false, close)
                        .test_support()
                        .track_focus(&focus),
                ),
            )
    });
    window.focus(&first, cx);
}

impl Render for Options {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = match self.tab {
            Tab::General => self.general(cx),
            Tab::Addresses => self.show_addresses(window, cx),
            Tab::Profiles => self.show_profiles(window, cx),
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
                    .child(self.tab(Tab::Addresses, cx))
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
        // From the tray: a dialog that is open comes first.
        if window.has_active_dialog(cx) {
            return;
        }
        let (region, method) = (snapshot.default_region.clone(), snapshot.method);
        let hours = snapshot.console_hours;
        self.close_menu(window, cx);
        let view = cx.entity();
        let options = cx.new(|cx| Options::new(view, &region, method, hours, window, cx));
        window.open_dialog(cx, move |dialog, _, _| {
            let escape = options.clone();
            dialog
                // Plain text, or the dialog has no name for a screen reader.
                .title("Options")
                .text_color(color(theme::BRIGHT))
                .w(px(460.))
                .on_cancel(move |_, window, cx| {
                    let changing = escape.read(cx).is_changing();
                    if changing {
                        escape.update(cx, |o, cx| o.back_to_adding(window, cx));
                    }
                    !changing
                })
                .child(options.clone())
        });
    }
}
