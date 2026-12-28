//! The window: what the service says, and the little it holds itself (FR-009): section, search,
//! sort, selection and layout.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::dialog::DialogId;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::component::table::{TableEvent, TableState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, KeyBinding, NoAction, ParentElement as _, Pixels, Point,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window,
    WindowBounds, actions, div, px,
};
use paguri_core::address::AddressId;
use paguri_core::integration::{Integration, IntegrationId};
use paguri_core::layout::{Layout, Mode, Place};
use paguri_core::list::{self, Column, Filter, Section, Sort};
use paguri_core::profile::ProfileName;
use paguri_core::session::{Assumer, Session, SessionId, SessionKind, State};
use paguri_service::{
    About, Code, Command, Commands, Error, Event, Link, Purpose, Snapshot, release_page,
};

use crate::assets::{Icon, mark};
use crate::change::Change;
use crate::integration_form::Form;
use crate::messages::{self, Message, StartsFrom};
use crate::mfa_code::MfaCode;
use crate::session_form::SessionForm;
use crate::table::{self, Sessions};
use crate::theme::{self, TextSize as _, color};
use crate::widgets::{button, on_click, quiet_button};

actions!(
    paguri,
    [
        FocusSearch,
        ClearSearch,
        FirstRow,
        Toggle,
        OpenMenu,
        CloseWindow,
        Quit
    ]
);

const SAVE_AFTER: Duration = Duration::from_millis(500);

pub fn bind_keys(cx: &mut App) {
    let table = Some("DataTable");
    let search = Some("Search > Input");
    let (quit, find) = if cfg!(target_os = "macos") {
        ("cmd-q", "cmd-f")
    } else {
        ("ctrl-q", "ctrl-f")
    };
    cx.bind_keys([
        KeyBinding::new(quit, Quit, None),
        KeyBinding::new(find, FocusSearch, None),
        KeyBinding::new("escape", ClearSearch, search),
        KeyBinding::new("enter", FirstRow, search),
        KeyBinding::new("down", FirstRow, search),
        KeyBinding::new("enter", Toggle, table),
        KeyBinding::new("shift-f10", OpenMenu, table),
        KeyBinding::new("menu", OpenMenu, table),
        KeyBinding::new("shift-f10", OpenMenu, Some("Integration")),
        KeyBinding::new("menu", OpenMenu, Some("Integration")),
        KeyBinding::new("shift-f10", OpenMenu, Some("Segment")),
        KeyBinding::new("menu", OpenMenu, Some("Segment")),
        // The dialog would take it from the button that has the focus.
        KeyBinding::new("enter", NoAction, Some("Options")),
        // The table would select a column, and with it no session.
        KeyBinding::new("left", NoAction, table),
        KeyBinding::new("right", NoAction, table),
    ]);
}

pub fn start_name(state: State) -> &'static str {
    match state {
        State::Inactive => "Start Session",
        State::Pending | State::Active => "Stop Session",
    }
}

pub fn pin_name(session: &Session) -> &'static str {
    if session.pinned {
        "Unpin Session"
    } else {
        "Pin Session"
    }
}

/// Starts what is inactive and stops the rest.
pub fn toggle(snapshot: &Snapshot, id: SessionId) -> Option<Command> {
    let (_, state) = snapshot.sessions.iter().find(|(s, _)| s.id() == id)?;
    Some(match state {
        State::Inactive => Command::Start {
            session: id,
            agreement: None,
        },
        State::Pending | State::Active => Command::Stop(id),
    })
}

pub fn sync_all(snapshot: &Snapshot) -> impl Iterator<Item = Command> {
    let integrations = snapshot.integrations.iter();
    integrations.map(|(integration, _)| Command::Sync(integration.id()))
}

/// What the button of a message or a notification offers. By the number of an integration, an
/// address or an IAM User, which are never the same.
pub fn log_in(snapshot: &Snapshot, number: u64) -> Option<Command> {
    let mut addresses = snapshot.addresses.iter().map(|(a, _)| a.id());
    if let Some(id) = addresses.find(|id| id.number() == number) {
        return Some(Command::LogInToAddress(id));
    }
    let mut integrations = snapshot.integrations.iter().map(|(i, _)| i.id());
    if let Some(id) = integrations.find(|id| id.number() == number) {
        return Some(Command::LogIn(id));
    }
    let mut sessions = snapshot.sessions.iter().map(|(s, _)| s.id());
    let user = sessions.find(|id| id.number() == number);
    user.map(Command::EnterCode)
}

/// The button that agrees to a question.
#[derive(Clone, Copy)]
pub(crate) enum Agree {
    Change,
    Delete,
    LogOut,
    Replace,
    Restart,
}

pub(crate) struct ShownMenu {
    pub popup: Entity<PopupMenu>,
    pub at: Point<Pixels>,
    pub back: FocusHandle,
    pub _closed: Subscription,
}

pub struct MainWindow {
    /// Or why there is no service.
    commands: Result<Commands, SharedString>,
    /// None until the service said something.
    pub(crate) snapshot: Option<Snapshot>,
    pub(crate) section: Section,
    pub(crate) search: Entity<InputState>,
    pub(crate) filter: Filter,
    /// Whether the row of filters is shown.
    pub(crate) filters_shown: bool,
    /// For the filters, when they are saved.
    pub(crate) segment_name: Entity<InputState>,
    sort: Option<Sort>,
    /// Whether the last click on a row was with Ctrl or Command.
    pub(crate) for_console: bool,
    pub(crate) selected: Option<SessionId>,
    pub(crate) layout: Layout,
    folder: PathBuf,
    saving: Option<Task<()>>,
    pub(crate) table: Entity<TableState<Sessions>>,
    pub(crate) menu: Option<ShownMenu>,
    pub(crate) form: Option<(DialogId, Entity<Form>)>,
    pub(crate) change: Option<(DialogId, Entity<Change>)>,
    /// The last question about each session.
    pub(crate) questions: HashMap<SessionId, DialogId>,
    /// The login window, and the code it shows.
    pub(crate) waiting: Option<(DialogId, Code)>,
    pub(crate) session_form: Option<(DialogId, Entity<SessionForm>)>,
    pub(crate) mfa_code: Option<(DialogId, Entity<MfaCode>)>,
    /// The dialog beside the browser window with this page.
    pub(crate) login_window: Option<(DialogId, AddressId)>,
    /// Has the focus while no part of the window can have it, so that keys still reach the window.
    pub(crate) focus: FocusHandle,
    _subscriptions: [Subscription; 7],
}

impl MainWindow {
    pub fn new(
        commands: Result<Commands, Error>,
        folder: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx));
        let segment_name = cx.new(|cx| InputState::new(window, cx).placeholder("Segment name"));
        let layout = Layout::load(&folder);
        let sessions = Sessions {
            rows: Vec::new(),
            columns: shown_columns(&layout),
            sort: None,
            section: Section::All,
            filtered: false,
            search: SharedString::default(),
            view: cx.weak_entity(),
        };
        let table = cx.new(|cx| table::state(sessions, window, cx));
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let subscriptions = [
            cx.subscribe(&search, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.refresh(cx);
                }
            }),
            cx.subscribe_in(
                &segment_name,
                window,
                |this, _, event, window, cx| match event {
                    InputEvent::Change => cx.notify(),
                    InputEvent::PressEnter { .. } => this.save_segment(window, cx),
                    _ => {}
                },
            ),
            cx.subscribe_in(&table, window, Self::on_table),
            cx.on_focus_lost(window, |this, window, cx| {
                let sessions = this.snapshot.as_ref().map(|s| s.sessions.len());
                if sessions.unwrap_or(0) > 0 {
                    this.focus_table(window, cx);
                } else {
                    window.focus(&this.focus, cx);
                }
            }),
            cx.observe_window_bounds(window, |this, window, cx| this.save_soon(window, cx)),
            // Closed, or quit with the window open.
            cx.on_release(|this, _| this.save()),
            cx.on_app_quit(|this, _| {
                this.save();
                async {}
            }),
        ];
        Self {
            commands: commands.map_err(|e| format!("{e}.").into()),
            snapshot: None,
            section: Section::All,
            search,
            filter: Filter::default(),
            filters_shown: false,
            segment_name,
            sort: None,
            for_console: false,
            selected: None,
            layout,
            folder,
            saving: None,
            table,
            menu: None,
            form: None,
            change: None,
            questions: HashMap::new(),
            waiting: None,
            session_form: None,
            mfa_code: None,
            login_window: None,
            focus,
            _subscriptions: subscriptions,
        }
    }

    /// `message`: what is said about it, and the number of what it is about.
    pub(crate) fn hear(
        &mut self,
        event: Event,
        message: Option<(Message, u64)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            Event::Changed(snapshot) => {
                self.snapshot = Some(snapshot);
                self.follow_session_form(window, cx);
                self.follow_login(window, cx);
                self.follow_login_window(window, cx);
                self.follow_code(window, cx);
                self.follow_change(window, cx);
                self.refresh(cx);
            }
            Event::Failed {
                about: About::NewIntegration,
                error,
            } => {
                if let Some((_, form)) = &self.form {
                    form.update(cx, |form, cx| form.failed(&error, cx));
                }
            }
            Event::Failed {
                about: About::SessionForm,
                error,
            } if self.session_form.is_some() => {
                if let Some((_, form)) = &self.session_form {
                    form.update(cx, |form, cx| form.failed(&error, cx));
                }
            }
            Event::AskToReplace {
                session,
                profile,
                question,
            } => self.ask_to_replace(session, &profile, question, window, cx),
            Event::Saved(id) => self.session_saved(id, window, cx),
            Event::Tested { session, result } => {
                if let Some((_, form)) = &self.session_form {
                    let assumer = form.read(cx).assumer(cx).map(|a| self.starts_from(&a));
                    form.update(cx, |f, cx| {
                        f.tested(session, &result, assumer.as_ref(), cx);
                    });
                }
            }
            Event::ChooseRole { session, roles } => {
                self.choose_role(session, roles, window, cx);
            }
            _ => {
                if let Some((message, about)) = message {
                    messages::show(message, about, cx.weak_entity(), window, cx);
                }
            }
        }
    }

    /// The window goes. What it holds may hold the window.
    pub(crate) fn let_go(&mut self) {
        self.save();
        self.mfa_code = None;
    }

    /// Decides the rows again and looks up the selected one. A session that is no longer shown is
    /// not selected: nothing may act on what cannot be seen.
    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        let search = self.search.read(cx).value();
        let rows = list::rows(
            &snapshot.sessions,
            self.section,
            &self.filter,
            &search,
            self.sort,
        );
        let rows: Vec<_> = rows
            .into_iter()
            .map(|row| snapshot.sessions[row].clone())
            .collect();
        let selected = rows.iter().position(|(s, _)| Some(s.id()) == self.selected);
        if selected.is_none() {
            self.selected = None;
        }
        self.table.update(cx, |table, cx| {
            let sessions = table.delegate_mut();
            sessions.rows = rows;
            sessions.sort = self.sort;
            sessions.section = self.section;
            sessions.search = search;
            sessions.filtered = !self.filter.is_empty();
            match selected {
                _ if table.selected_row() == selected => {}
                Some(row) => table.set_selected_row(row, cx),
                None => table.clear_selection(cx),
            }
            cx.notify();
        });
        cx.notify();
    }

    fn on_table(
        &mut self,
        table: &Entity<TableState<Sessions>>,
        event: &TableEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TableEvent::SelectRow(_) | TableEvent::ClearSelection => {
                let table = table.read(cx);
                let row = table.selected_row();
                let row = row.and_then(|row| table.delegate().rows.get(row));
                self.selected = row.map(|(session, _)| session.id());
                cx.notify();
            }
            // With Ctrl or Command the first click has opened the web console.
            TableEvent::DoubleClickedRow(_) if self.for_console => {}
            TableEvent::DoubleClickedRow(_) => self.toggle_selected(),
            TableEvent::RightClickedRow(Some(row)) => {
                let row = *row;
                self.selected = table.read(cx).delegate().rows.get(row).map(|(s, _)| s.id());
                // Also keeps the menu of the component away, which has no entries.
                table.update(cx, |table, cx| table.set_selected_row(row, cx));
                self.open_menu(window.mouse_position(), window, cx);
            }
            _ => {}
        }
    }

    pub(crate) fn session(&self, id: SessionId) -> Option<&(Session, State)> {
        let sessions = &self.snapshot.as_ref()?.sessions;
        sessions.iter().find(|(session, _)| session.id() == id)
    }

    pub(crate) fn names_of(&self, wanted: impl Fn(&Session) -> bool) -> Vec<SharedString> {
        let sessions = self.snapshot.iter().flat_map(|s| &s.sessions);
        let sessions = sessions.filter(|(s, _)| wanted(s));
        sessions.map(|(s, _)| list::full_name(s).into()).collect()
    }

    /// Its session may be away until the next login.
    pub(crate) fn starts_from(&self, assumer: &Assumer) -> StartsFrom {
        let sessions = self.snapshot.as_ref().map_or(&[][..], |s| &s.sessions);
        messages::starts_from(sessions, assumer)
    }

    pub(crate) fn selected_session(&self) -> Option<(&Session, State)> {
        let (session, state) = self.session(self.selected?)?;
        Some((session, *state))
    }

    /// `default` first, then by name.
    pub(crate) fn profiles(&self) -> Vec<ProfileName> {
        let profiles = self.snapshot.iter().flat_map(|s| &s.profiles);
        let mut profiles: Vec<_> = profiles.cloned().collect();
        profiles.sort_by_cached_key(|p| (!p.is_default(), p.as_str().to_lowercase(), p.clone()));
        profiles
    }

    pub(crate) fn integration_of(&self, id: IntegrationId) -> Option<&(Integration, Link)> {
        let integrations = &self.snapshot.as_ref()?.integrations;
        integrations.iter().find(|(i, _)| i.id() == id)
    }

    pub(crate) fn sync_all(&self) {
        self.snapshot
            .iter()
            .flat_map(sync_all)
            .for_each(|c| self.send(c));
    }

    pub(crate) fn log_in(&self, number: u64) {
        let command = self.snapshot.as_ref().and_then(|s| log_in(s, number));
        command.into_iter().for_each(|c| self.send(c));
    }

    pub(crate) fn open_release_page(&self, cx: &mut Context<Self>) {
        let newer = self.snapshot.as_ref();
        if let Some(newer) = newer.and_then(|s| s.versions.newer.as_ref()) {
            cx.open_url(&release_page(&newer.version));
        }
    }

    /// Asks first when sessions stop with it.
    pub(crate) fn restart_to_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sessions = self.snapshot.iter().flat_map(|s| &s.sessions);
        let run = sessions.filter(|(_, state)| *state != State::Inactive);
        let names: Vec<_> = run.map(|(s, _)| list::full_name(s).into()).collect();
        let command = Command::RestartToUpdate;
        if names.is_empty() {
            return self.send(command);
        }
        let text = question("These sessions stop:".into(), names);
        let title = "Restart Paguri?".into();
        self.ask(title, Agree::Restart, text, command, window, cx);
    }

    pub(crate) fn send(&self, command: Command) {
        if let Ok(commands) = &self.commands {
            commands.send(command);
        }
    }

    pub(crate) fn toggle(&self, id: SessionId) {
        let command = self.snapshot.as_ref().and_then(|s| toggle(s, id));
        command.into_iter().for_each(|c| self.send(c));
    }

    fn toggle_selected(&self) {
        if let Some(id) = self.selected {
            self.toggle(id);
        }
    }

    pub(crate) fn console(&self, session: SessionId, purpose: Purpose) {
        if self.session(session).is_some_and(|(s, _)| s.has_console()) {
            self.send(Command::Console { session, purpose });
        }
    }

    pub(crate) fn toggle_pin(&self, id: SessionId) {
        if let Some((session, _)) = self.session(id) {
            let mut session = session.clone();
            session.pinned = !session.pinned;
            self.send(Command::ChangeSession(session));
        }
    }

    pub(crate) fn ask_to_delete(
        &mut self,
        id: SessionId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((session, _)) = self.session(id) else {
            return;
        };
        let title = SharedString::from(format!("Delete {}?", session.alias));
        let assumer = Assumer::of(session);
        let chained = self.names_of(|s| assumer.is_some() && s.assumer() == assumer.as_ref());
        let text = match session.kind {
            _ if !chained.is_empty() => {
                "It stops if it is active. These sessions start from it and go too:"
            }
            SessionKind::SingleSignOn { .. } => {
                "It stops if it is active. The next sync of its integration brings it back."
            }
            _ => "It stops if it is active. It cannot be brought back.",
        };
        let text = question(text.into(), chained);
        let command = Command::DeleteSession(id);
        self.ask(title, Agree::Delete, text, command, window, cx);
    }

    /// Sends the command when the person agrees.
    pub(crate) fn ask(
        &mut self,
        title: SharedString,
        agree: Agree,
        content: impl Fn() -> AnyElement + 'static,
        command: Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> DialogId {
        let view = cx.entity();
        let (cancel, yes) = (cx.focus_handle(), cx.focus_handle());
        let (cancel, yes) = (cancel.tab_stop(true), yes.tab_stop(true));
        let first = cancel.clone();
        let name = match agree {
            Agree::Change => "Change",
            Agree::Delete => "Delete",
            Agree::LogOut => "Log out",
            Agree::Replace => "Replace",
            Agree::Restart => "Restart",
        };
        self.close_menu(window, cx);
        let id = window.open_dialog(cx, move |dialog, _, _| {
            let confirm = {
                let (view, command) = (view.clone(), command.clone());
                move |cx: &mut App| view.read(cx).send(command.clone())
            };
            let press = confirm.clone();
            let close = on_click(|window, cx| window.close_dialog(cx));
            let press = on_click(move |window, cx| {
                press(cx);
                window.close_dialog(cx);
            });
            let focused = yes.clone();
            dialog
                .title(title.clone())
                .w(px(400.))
                .close_button(false)
                // `Enter` comes here instead of to the button that has the focus.
                .on_ok(move |_, window, cx| {
                    if focused.is_focused(window) {
                        confirm(cx);
                    }
                    // Not left to the dialog, which returns the focus only after its animation.
                    window.close_dialog(cx);
                    false
                })
                .child(div().text_color(color(theme::MUTED)).child(content()))
                .footer(match agree {
                    Agree::Change | Agree::Delete | Agree::LogOut | Agree::Restart => div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(
                            button("cancel", "Cancel", None, false, close)
                                .test_support()
                                .track_focus(&cancel),
                        )
                        .child(
                            button("agree", name, None, true, press)
                                .test_support()
                                .track_focus(&yes),
                        ),
                    Agree::Replace => div()
                        .flex()
                        .gap(px(8.))
                        .child(
                            button("agree", name, None, true, press)
                                .test_support()
                                .track_focus(&yes),
                        )
                        .child(
                            quiet_button("cancel", "Cancel", close)
                                .test_support()
                                .track_focus(&cancel),
                        ),
                })
        });
        // `Enter` by accident agrees to nothing.
        window.focus(&first, cx);
        id
    }

    pub(crate) fn show(&mut self, section: Section, cx: &mut Context<Self>) {
        self.leave_segment();
        self.section = section;
        self.refresh(cx);
    }

    pub(crate) fn sort_by(&mut self, column: Column, cx: &mut Context<Self>) {
        self.sort = list::next_sort(self.sort, column);
        self.refresh(cx);
    }

    pub(crate) fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |search, cx| {
            search.set_value("", window, cx);
            search.focus(window, cx);
        });
        self.refresh(cx);
    }

    pub(crate) fn focus_table(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.table.focus_handle(cx), cx);
    }

    fn first_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.table.update(cx, |table, cx| {
            if !table.delegate().rows.is_empty() {
                table.set_selected_row(0, cx);
                table.scroll_to_row(0, cx);
                window.focus(&table.focus_handle(cx), cx);
            }
        });
    }

    pub(crate) fn toggle_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.layout.sidebar = !self.layout.sidebar;
        self.save_soon(window, cx);
        cx.notify();
    }

    pub(crate) fn toggle_column(
        &mut self,
        column: Column,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.layout.toggle(column);
        self.save_soon(window, cx);
        let columns = shown_columns(&self.layout);
        self.table.update(cx, |table, cx| {
            table.delegate_mut().columns = columns;
            table.refresh(cx);
        });
        cx.notify();
    }

    pub(crate) fn fold_segments(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.layout.segments = !self.layout.segments;
        self.save_soon(window, cx);
        cx.notify();
    }

    fn save_soon(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.layout.place = Some(place(window, cx));
        self.saving = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_AFTER).await;
            let _ = this.update(cx, |this, _| this.save());
        }));
    }

    /// Nothing is lost that a message would be worth when this fails.
    pub(crate) fn save(&self) {
        let _ = self.layout.save(&self.folder);
    }

    fn content(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let content = div().flex_1().min_w_0().h_full().flex().flex_col();
        if let Err(problem) = &self.commands {
            let text = problem.clone();
            return content.child(middle("problem", "Paguri cannot start", text).test_support());
        }
        let Some(snapshot) = &self.snapshot else {
            return content;
        };
        if snapshot.sessions.is_empty() {
            let text = "Add an integration to bring in your AWS Single Sign-On accounts, or \
                        create a session yourself.";
            let add = Some(Icon::Add);
            let view = cx.entity();
            let open = on_click(move |window, cx| {
                view.update(cx, |v, cx| v.open_form(None, window, cx));
            });
            let view = cx.entity();
            let by_hand = on_click(move |window, cx| {
                view.update(cx, |v, cx| v.open_session_form(None, window, cx));
            });
            let buttons = div()
                .mt(px(4.))
                .flex()
                .gap(px(8.))
                .child(
                    button("first-integration", "Add Integration", add, true, open).test_support(),
                )
                .child(button("first-session", "Add Session", add, false, by_hand).test_support());
            let middle = middle("first-run", "No sessions yet", text.into());
            return content.child(middle.child(buttons));
        }
        let filters = self.filters_shown.then(|| self.filters(cx));
        let bar = self
            .selected_session()
            .map(|(session, state)| self.action_bar(session, state, cx));
        content
            .children(filters)
            .child(div().flex_1().min_h_0().child(table::table(&self.table)))
            .children(bar)
    }
}

fn shown_columns(layout: &Layout) -> Vec<Column> {
    let all = Column::ALL.into_iter();
    all.filter(|c| layout.shows(*c)).collect()
}

/// A sentence, and the sessions that it names. The list scrolls.
pub(crate) fn question(text: SharedString, names: Vec<SharedString>) -> impl Fn() -> AnyElement {
    move || {
        let lines = names
            .iter()
            .map(|name| div().truncate().child(name.clone()));
        let list = div()
            .id("going-too")
            .mt(px(8.))
            .max_h(px(160.))
            .overflow_y_scroll()
            .text_color(color(theme::BRIGHT))
            .children(lines)
            .test_support();
        div()
            .child(text.clone())
            .when(!names.is_empty(), |d| d.child(list))
            .into_any_element()
    }
}

fn middle(
    id: &'static str,
    title: &'static str,
    text: SharedString,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(12.))
        .child(mark(72.))
        .child(
            div()
                .text_px(18.)
                .font_semibold()
                .text_color(color(theme::BRIGHT))
                .child(title),
        )
        .child(
            div()
                .w(px(350.))
                .text_center()
                .line_height(px(20.))
                .text_color(color(theme::MUTED))
                .child(text),
        )
}

fn place(window: &Window, cx: &App) -> Place {
    let (mode, bounds) = match window.window_bounds() {
        WindowBounds::Windowed(bounds) => (Mode::Windowed, bounds),
        WindowBounds::Maximized(bounds) => (Mode::Maximized, bounds),
        WindowBounds::Fullscreen(bounds) => (Mode::FullScreen, bounds),
    };
    let display = window.display(cx).and_then(|d| d.uuid().ok());
    Place {
        x: bounds.origin.x.as_f32(),
        y: bounds.origin.y.as_f32(),
        width: bounds.size.width.as_f32(),
        height: bounds.size.height.as_f32(),
        mode,
        display: display.map(|id| id.to_string()),
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("paguri")
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .bg(color(theme::BACKGROUND))
            .font_family(theme::SANS)
            .text_px(13.)
            .text_color(color(theme::FOREGROUND))
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                this.search
                    .update(cx, |search, cx| search.focus(window, cx));
            }))
            .on_action(
                cx.listener(|this, _: &ClearSearch, window, cx| this.clear_search(window, cx)),
            )
            .on_action(cx.listener(|this, _: &FirstRow, window, cx| this.first_row(window, cx)))
            .on_action(cx.listener(|this, _: &Toggle, window, cx| {
                // A column name is inside the table and has the focus itself.
                if this.table.focus_handle(cx).is_focused(window) {
                    this.toggle_selected();
                } else {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|this, _: &OpenMenu, window, cx| {
                this.open_menu(this.below_selected(cx), window, cx);
            }))
            .child(self.title_bar(window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when(self.layout.sidebar, |d| d.child(self.sidebar(cx)))
                    .child(self.content(cx)),
            )
            .children(self.menu_layer())
    }
}
