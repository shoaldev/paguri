//! Paguri as long as it runs, with a window or without (008, research R1). The only one who hears the
//! service: feeds the tray, notifies, and hands everything to the window. When only the person can go
//! on, it opens one.

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, ClipboardItem, Context, Entity,
    SystemNotificationResponse, Task, TaskExt as _, WeakEntity, Window,
};
use paguri_core::layout::Layout;
use paguri_core::session::{Assumer, Session, SessionId, SessionKind, State};
use paguri_service::{About, Code, Command, Commands, Error, Event, Link, Purpose, Snapshot};

use crate::messages::{self, Level, Message, NETWORK, NEW_VERSION, NO_TRAY};
use crate::tray::Click;
use crate::window::{self, CloseWindow, MainWindow, Quit};
use crate::{integration_form, notifications};

/// Failures that come together are one notification.
const TOGETHER: Duration = Duration::from_secs(1);

/// Whether something shows the icon of the tray now. Asked each time the window closes.
pub type HasTray = Rc<dyn Fn(&App) -> Task<bool>>;

pub struct Background {
    /// Or why there is no service.
    commands: Result<Commands, Error>,
    folder: PathBuf,
    has_tray: HasTray,
    pub(crate) snapshot: Option<Snapshot>,
    window: Option<(AnyWindowHandle, WeakEntity<MainWindow>)>,
    opening: Option<Task<()>>,
    /// For the next window: the questions it has to ask at once, and whether to open Options.
    questions: Vec<Event>,
    wants_options: bool,
    /// And what failed without one, the newest for each number.
    missed: Vec<(u64, Message)>,
    /// The network is away, and the person knows. The end of the first keys.
    no_network: Option<SystemTime>,
    /// Its page was opened.
    code: Option<Code>,
    /// Not notified yet.
    failures: Vec<Failure>,
    /// The sessions that a notification is about, by its number.
    notified: HashMap<u64, Vec<SessionId>>,
}

struct Failure {
    /// Of the integration, the address or the IAM User that the session needs; else its own.
    place: u64,
    session: Option<SessionId>,
    message: Message,
}

impl Background {
    /// Without a window: see `open`.
    pub fn new(
        commands: Result<Commands, Error>,
        folder: PathBuf,
        has_tray: HasTray,
        cx: &mut App,
    ) -> Entity<Self> {
        let events = commands.as_ref().ok().map(Commands::listen);
        let background = cx.new(|_| Self {
            commands,
            folder,
            has_tray,
            snapshot: None,
            window: None,
            opening: None,
            questions: Vec::new(),
            wants_options: false,
            missed: Vec::new(),
            no_network: None,
            code: None,
            failures: Vec::new(),
            notified: HashMap::new(),
        });
        if let Some(mut events) = events {
            let this = background.downgrade();
            cx.spawn(async move |cx| {
                while let Some(event) = events.recv().await {
                    if this.update(cx, |this, cx| this.hear(event, cx)).is_err() {
                        return;
                    }
                }
                // The service has stopped every session, as when the computer shuts down.
                cx.update(|cx| cx.dispatch_action(&Quit));
            })
            .detach();
        }
        let this = background.downgrade();
        cx.on_action(move |_: &CloseWindow, cx| {
            let _ = this.update(cx, |this, cx| {
                if this.close(cx) {
                    this.in_window(cx, |_, window, _| window.remove_window());
                }
            });
        });
        let this = background.downgrade();
        cx.on_system_notification_response(move |response, cx| {
            let _ = this.update(cx, |this, cx| this.respond(&response, cx));
        });
        background
    }

    fn send(&self, command: Command) {
        if let Ok(commands) = &self.commands {
            commands.send(command);
        }
    }

    /// None without a window.
    pub(crate) fn in_window<R>(
        &self,
        cx: &mut App,
        f: impl FnOnce(&mut MainWindow, &mut Window, &mut Context<MainWindow>) -> R,
    ) -> Option<R> {
        let (window, view) = self.window.as_ref()?;
        let done = window.update(cx, |_, window, cx| {
            view.update(cx, |view, cx| f(view, window, cx))
        });
        done.ok()?.ok()
    }

    /// Brings the window to the front, a new one if there is none.
    pub fn open(&mut self, cx: &mut Context<Self>) {
        cx.activate(true);
        let shown = self.in_window(cx, |_, window, _| window.activate_window());
        if shown.is_some() || self.opening.is_some() {
            return;
        }
        let options = crate::options(&Layout::load(&self.folder), cx);
        let commands = self.commands.clone();
        let folder = self.folder.clone();
        let this = cx.weak_entity();
        let opened = gpui_kit::open_window(options, cx, move |window, cx| {
            window.on_window_should_close(cx, move |_, cx| {
                this.update(cx, |this, cx| this.close(cx)).unwrap_or(true)
            });
            cx.new(|cx| MainWindow::new(commands, folder, window, cx))
        });
        self.opening = Some(cx.spawn(async move |this, cx| {
            let opened = opened.await;
            let _ = this.update(cx, |this, cx| {
                this.opening = None;
                match opened {
                    Ok((window, view)) => {
                        this.window = Some((window, view.downgrade()));
                        this.fill(cx);
                    }
                    Err(error) => Task::ready(Err::<(), _>(error)).detach_and_log_err(cx),
                }
            });
        }));
    }

    /// What a new window has to know.
    fn fill(&mut self, cx: &mut Context<Self>) {
        let Some(snapshot) = self.snapshot.clone() else {
            return;
        };
        let mut missed = std::mem::take(&mut self.missed);
        if let Some(ends_at) = self.no_network {
            let message = messages::no_network(ends_at, SystemTime::now());
            missed.push((NETWORK, message));
        }
        let questions = std::mem::take(&mut self.questions);
        let wants_options = std::mem::take(&mut self.wants_options);
        self.in_window(cx, |view, window, cx| {
            view.hear(Event::Changed(snapshot), None, window, cx);
            for (about, message) in missed {
                messages::show(message, about, cx.weak_entity(), window, cx);
            }
            for question in questions {
                view.hear(question, None, window, cx);
            }
            if wants_options {
                view.open_options(window, cx);
            }
            window.activate_window();
        });
    }

    /// Whether the window may go at once. If not, it goes or is minimized when it is known whether a
    /// tray can bring it back.
    fn close(&mut self, cx: &mut Context<Self>) -> bool {
        if self.commands.is_err() {
            return true;
        }
        let has_tray = (self.has_tray)(cx);
        cx.spawn(async move |this, cx| {
            let has_tray = has_tray.await;
            let _ = this.update(cx, |this, cx| {
                if has_tray {
                    this.in_window(cx, |view, window, _| {
                        view.let_go();
                        window.remove_window();
                    });
                } else {
                    this.minimize(cx);
                }
            });
        })
        .detach();
        false
    }

    fn minimize(&self, cx: &mut Context<Self>) {
        self.in_window(cx, |view, window, cx| {
            if !view.layout.told_no_tray {
                view.layout.told_no_tray = true;
                view.save();
                let message = messages::no_tray();
                notifications::show(NO_TRAY, &message.title, &message.text, cx);
                messages::show(message, NO_TRAY, cx.weak_entity(), window, cx);
            }
            // The window of a test cannot.
            #[cfg(not(test))]
            window.minimize_window();
        });
    }

    /// A click in the menu of the tray.
    pub(crate) fn clicked(&mut self, click: Click, cx: &mut Context<Self>) {
        match click {
            Click::Toggle(id) => {
                let command = self.snapshot.as_ref().and_then(|s| window::toggle(s, id));
                command.into_iter().for_each(|c| self.send(c));
            }
            Click::Sync => {
                let commands = self.snapshot.iter().flat_map(window::sync_all);
                commands.for_each(|c| self.send(c));
            }
            Click::Show => self.open(cx),
            Click::Options => {
                self.open(cx);
                let opened = self.in_window(cx, |view, window, cx| view.open_options(window, cx));
                if opened.is_none() {
                    self.wants_options = true;
                }
            }
            Click::Quit => cx.dispatch_action(&Quit),
        }
    }

    /// The person pressed something in a notification.
    fn respond(&mut self, response: &SystemNotificationResponse, cx: &mut Context<Self>) {
        let Some((number, logs_in)) = notifications::answer(response) else {
            return;
        };
        self.open(cx);
        if logs_in {
            let command = self.snapshot.as_ref();
            let command = command.and_then(|s| window::log_in(s, number));
            command.into_iter().for_each(|c| self.send(c));
        }
    }

    fn hear(&mut self, event: Event, cx: &mut Context<Self>) {
        match &event {
            Event::Changed(_) => return self.changed(event, cx),
            Event::Show => return self.open(cx),
            Event::Restart => return cx.dispatch_action(&Quit),
            Event::CodeAccepted(id) => return self.settled(id.number(), cx),
            Event::NetworkBack => {
                self.no_network = None;
                return self.settled(NETWORK, cx);
            }
            // The address goes on to the system and is not kept.
            Event::Console {
                purpose, address, ..
            } => match purpose {
                Purpose::Open => return cx.open_url(address.expose()),
                Purpose::Copy => {
                    let item = ClipboardItem::new_string(address.expose().to_owned());
                    cx.write_to_clipboard(item);
                }
            },
            Event::NoNetwork { ends_at } => self.no_network = Some(*ends_at),
            _ => {}
        }
        let snapshot = self.snapshot.as_ref();
        let message = snapshot.and_then(|s| messages::about(&event, s));
        if let Some((message, about)) = &message {
            self.notify(&event, message, *about, cx);
        }
        let heard = self.in_window(cx, |view, window, cx| {
            view.hear(event.clone(), message.clone(), window, cx);
        });
        if heard.is_some() {
            return;
        }
        match event {
            Event::AskToReplace { .. } | Event::ChooseRole { .. } => {
                self.questions.push(event);
                self.open(cx);
            }
            // Every window is told of it.
            Event::NoNetwork { .. } => {}
            _ => {
                if let Some((message, about)) = message {
                    self.missed.retain(|(other, _)| *other != about);
                    self.missed.push((about, message));
                }
            }
        }
    }

    fn changed(&mut self, event: Event, cx: &mut Context<Self>) {
        let Event::Changed(snapshot) = &event else {
            return;
        };
        let old = self.snapshot.replace(snapshot.clone());
        let mut asks = false;
        if let Some(old) = &old {
            for number in settled(old, snapshot) {
                self.settled(number, cx);
            }
            self.forget_what_runs(old, cx);
            asks = asks_the_person(old, snapshot);
        }
        // Here, so that a window that is closed and opened again does not open it twice.
        let code = snapshot.login.as_ref().and_then(|l| l.code.clone());
        if code != self.code {
            if let Some(code) = &code {
                integration_form::open_page(code, cx);
            }
            self.code = code;
        }
        let heard = self.in_window(cx, |view, window, cx| view.hear(event, None, window, cx));
        if heard.is_none() && asks {
            self.open(cx);
        }
        cx.notify();
    }

    /// The login or the code is there, or the network: takes back what was said about it.
    fn settled(&mut self, number: u64, cx: &mut Context<Self>) {
        notifications::take_back(number, cx);
        self.notified.remove(&number);
        self.failures.retain(|f| f.place != number);
        self.missed.retain(|(about, _)| *about != number);
        self.in_window(cx, |_, window, cx| messages::take_back(number, window, cx));
    }

    /// What failed before says nothing about a session that is active now, or gone.
    fn forget_what_runs(&mut self, old: &Snapshot, cx: &App) {
        let state = |snapshot: &Snapshot, id| {
            let mut sessions = snapshot.sessions.iter();
            let found = sessions.find(|(s, _)| s.id() == id);
            found.map(|(_, state)| *state)
        };
        let Some(now) = &self.snapshot else {
            return;
        };
        let runs = |id: SessionId| {
            let state_now = state(now, id);
            state_now.is_none()
                || state_now == Some(State::Active) && state(old, id) != Some(State::Active)
        };
        let ids = old.sessions.iter().map(|(s, _)| s.id());
        for id in ids.filter(|id| runs(*id)) {
            self.missed.retain(|(about, _)| *about != id.number());
            self.failures.retain(|f| f.session != Some(id));
            self.notified.retain(|number, sessions| {
                sessions.retain(|s| *s != id);
                if sessions.is_empty() {
                    notifications::take_back(*number, cx);
                }
                !sessions.is_empty()
            });
        }
    }

    /// Logins and codes always; the rest only when the person does not look at the window.
    fn notify(&mut self, event: &Event, message: &Message, about: u64, cx: &mut Context<Self>) {
        let failed = match event {
            Event::LoginEnds { .. } | Event::LoginNeeded { .. } => {
                return notifications::log_in(about, &message.title, &message.text, true, cx);
            }
            Event::LoginEnded { stopped, .. } => {
                let snapshot = self.snapshot.as_ref();
                let sessions = snapshot.map_or(&[][..], |s| &s.sessions);
                let stopped = sessions.iter().filter(|(s, _)| stopped.contains(&s.id()));
                let names: Vec<_> = stopped.map(|(s, _)| s.alias.as_str()).collect();
                let text = format!("{} stopped.", messages::names(&names));
                return notifications::log_in(about, &message.title, &text, false, cx);
            }
            Event::CodeNeeded { .. } => {
                return notifications::enter_code(about, &message.title, &message.text, cx);
            }
            Event::NoNetwork { .. } => None,
            // A renewal that is tried again is no failure yet.
            Event::Failed {
                about: About::Session(_),
                ..
            } if message.level == Level::Warning => return,
            Event::Failed { about, .. } => Some(about),
            _ => return,
        };
        let in_front = self.in_window(cx, |_, window, _| window.is_window_active());
        if in_front == Some(true) {
            return;
        }
        let Some(failed) = failed else {
            return notifications::show(about, &message.title, &message.text, cx);
        };
        let session = match failed {
            About::Session(id) | About::Console(id) => Some(*id),
            _ => None,
        };
        let snapshot = self.snapshot.as_ref();
        let place = snapshot.zip(session).and_then(|(s, id)| place(s, id));
        if self.failures.is_empty() {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(TOGETHER).await;
                let _ = this.update(cx, |this, cx| this.notify_failures(cx));
            })
            .detach();
        }
        let same = |f: &Failure| session.is_some() && f.session == session;
        self.failures.retain(|f| !same(f));
        self.failures.push(Failure {
            place: place.unwrap_or(about),
            session,
            message: message.clone(),
        });
    }

    /// One notification for each integration, address or IAM User.
    fn notify_failures(&mut self, cx: &App) {
        let mut failures = std::mem::take(&mut self.failures);
        while let Some(first) = failures.first() {
            let place = first.place;
            let (of_place, others) = failures.into_iter().partition(|f| f.place == place);
            failures = others;
            self.notify_together(place, &of_place, cx);
        }
    }

    fn notify_together(&mut self, place: u64, failures: &[Failure], cx: &App) {
        let ids: Vec<_> = failures.iter().filter_map(|f| f.session).collect();
        let Some(last) = failures.last() else {
            return;
        };
        let (title, text) = match self.snapshot.as_ref().filter(|_| ids.len() > 1) {
            None => (last.message.title.clone(), last.message.text.clone()),
            Some(snapshot) => {
                let sessions = snapshot.sessions.iter().map(|(s, _)| s);
                let failed = sessions.clone().filter(|s| ids.contains(&s.id()));
                let names: Vec<_> = failed.map(|s| s.alias.as_str()).collect();
                let mut integrations = snapshot.integrations.iter().map(|(i, _)| i);
                let integration = integrations.find(|i| i.id().number() == place);
                let mut users = sessions.clone().filter(|s| s.id().number() == place);
                // Not the address of a login page.
                let alias = integration.map(|i| &i.alias);
                let alias = alias.or(users.next().map(|s| &s.alias));
                let need = format!("{} need you", messages::sessions(ids.len(), ""));
                let title = alias.map_or_else(|| need.clone(), |a| format!("{a}: {need}"));
                (title, messages::names(&names))
            }
        };
        notifications::show(place, &title, &text, cx);
        self.notified.insert(place, ids);
    }
}

/// The numbers of the integrations and addresses that got a login, and that of a new version which
/// the person skipped.
fn settled(old: &Snapshot, now: &Snapshot) -> Vec<u64> {
    let mut settled = Vec::new();
    if old.versions.newer.is_some() && now.versions.newer.is_none() {
        settled.push(NEW_VERSION);
    }
    let logging_in = |s: &Snapshot| s.login.as_ref().and_then(|l| l.integration);
    if let Some(id) = logging_in(old).filter(|id| logging_in(now) != Some(*id)) {
        // After one that failed or was cancelled the integration has nothing more to do.
        let mut links = now.integrations.iter();
        if links.any(|(i, link)| i.id() == id && *link == Link::Busy) {
            settled.push(id.number());
        }
    }
    for (address, _) in now.addresses.iter().filter(|(a, _)| a.logged_in()) {
        let id = address.id();
        let mut before = old.addresses.iter();
        if before.any(|(a, _)| a.id() == id && !a.logged_in()) {
            settled.push(id.number());
        }
    }
    settled
}

/// Something new that only the person can answer.
fn asks_the_person(old: &Snapshot, now: &Snapshot) -> bool {
    let login = |s: &Snapshot| s.login.as_ref().and_then(|l| l.code.clone());
    let page = |s: &Snapshot| s.window.map(|w| w.address);
    let code = |s: &Snapshot| s.code.map(|c| (c.session, c.refused));
    login(now).is_some() && login(now) != login(old)
        || page(now).is_some() && page(now) != page(old)
        || code(now).is_some() && code(now) != code(old)
}

fn place(snapshot: &Snapshot, id: SessionId) -> Option<u64> {
    let sessions = || snapshot.sessions.iter().map(|(s, _)| s);
    let session = sessions().find(|s| s.id() == id)?;
    let of_chained = |s: &Session| s.assumer().cloned();
    let assumer = of_chained(session);
    let assumer = assumer.and_then(|a| sessions().find(|s| Assumer::of(s).as_ref() == Some(&a)));
    let session = assumer.unwrap_or(session);
    Some(match &session.kind {
        SessionKind::SingleSignOn { integration, .. } => integration.number(),
        SessionKind::Federated { address, .. } => address.number(),
        SessionKind::IamUser { .. } | SessionKind::IamRoleChained { .. } => session.id().number(),
    })
}
