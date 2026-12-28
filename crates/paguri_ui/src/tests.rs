//! The user stories of 004 to 007, 010 and 012 in a window without a display, with a real service, an AWS that the
//! test answers for, and everything on disk in a temporary folder.

// The stand-in for AWS is that of the service's own tests.
#[path = "../../paguri_service/tests/common/mod.rs"]
mod common;

use std::cell::Cell;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use gpui_kit::component::WindowExt as _;
use gpui_kit::test::{ClickOptions, TestEventExt as _, TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Entity, Focusable as _, Modifiers, MouseButton,
    SystemNotification, SystemNotificationResponse, Task, TestAppContext, VisualTestContext,
    Window,
};
use paguri_aws::Client;
use paguri_aws::stand_in::Answer;
use paguri_core::aws_files::Paths;
use paguri_core::integration::IntegrationId;
use paguri_core::keys::{AccessKeys, Keys};
use paguri_core::layout::Layout;
use paguri_core::profile::ProfileName;
use paguri_core::session::{Access, Assumer, Draft, Session, SessionId, SessionKind, State};
use paguri_core::workspace::{Method, Store};
use paguri_service::{Command, Commands, Config, Error, Install, Updates, prepare};
use tokio::sync::{mpsc, oneshot};

use common::{Aws, Company, HOUR, PAGE as COMPANY_PAGE, Person, Sts, role};

use crate::background::Background;
use crate::integration_form::Form;
use crate::theme;
use crate::tray::{self, Click, Entry, Shape};
use crate::window::{CloseWindow, MainWindow, Quit, bind_keys};

type Reply = oneshot::Sender<Result<Keys, Error>>;

/// Alias, role, profile, region, pinned. No role: an IAM user.
type Sample = (&'static str, &'static str, &'static str, &'static str, bool);

const OPTIONS: &str = if cfg!(windows) {
    "Options"
} else {
    "Options…"
};

const SAMPLES: [Sample; 4] = [
    ("Shop", "ReadOnly", "shop-prod", "ap-southeast-1", false),
    ("Shop", "Admin", "shop-prod", "ap-southeast-1", false),
    ("Billing", "Audit", "billing", "us-east-1", true),
    ("CI User", "", "ci", "us-west-2", false),
];

struct Harness<'a> {
    cx: &'a mut TestAppContext,
    window: AnyWindowHandle,
    view: Entity<MainWindow>,
    background: Entity<Background>,
    /// Whether something shows the icon of the tray.
    tray: Rc<Cell<bool>>,
    requests: mpsc::UnboundedReceiver<(Session, Reply)>,
    /// The service runs here, only while the test lets it.
    runtime: tokio::runtime::Runtime,
    folder: tempfile::TempDir,
    aws: Aws,
    company: Company,
    sts: Sts,
    /// What GitHub says of Paguri.
    releases: Arc<Mutex<&'static str>>,
}

fn runtime() -> tokio::runtime::Runtime {
    let mut builder = tokio::runtime::Builder::new_current_thread();
    // Its clock goes on only while a test waits.
    let builder = builder.enable_time().start_paused(true);
    builder.build().unwrap()
}

fn workspace(folder: &std::path::Path, samples: &[Sample]) {
    let mut store = Store::open(folder).unwrap();
    let filled = store.change(|w| {
        let start_url = "https://example.awsapps.com/start";
        let company = w.add_integration("Example Corp".into(), start_url, "eu-west-1".into())?;
        for (alias, role, profile, region, pinned) in samples {
            let profile = ProfileName::new(*profile)?;
            if !profile.is_default() && !w.profiles().contains(&profile) {
                w.add_profile(profile.clone())?;
            }
            let kind = match *role {
                "" => SessionKind::IamUser { mfa_device: None },
                role => SessionKind::SingleSignOn {
                    integration: company,
                    account_id: "111122223333".into(),
                    role: role.into(),
                },
            };
            let id = w.add_session((*alias).into(), kind, profile, (*region).into())?;
            let mut session = w.session(id).unwrap().clone();
            session.pinned = *pinned;
            w.change_session(session)?;
        }
        Ok(())
    });
    filled.unwrap();
}

impl<'a> Harness<'a> {
    fn new(cx: &'a mut TestAppContext) -> Self {
        Self::with(cx, &SAMPLES, "")
    }

    fn with(cx: &'a mut TestAppContext, samples: &[Sample], credentials: &str) -> Self {
        Self::with_login(cx, samples, credentials, HOUR)
    }

    /// A login lasts `life` seconds.
    fn with_login(
        cx: &'a mut TestAppContext,
        samples: &[Sample],
        credentials: &str,
        life: u64,
    ) -> Self {
        Self::with_updates(cx, samples, credentials, life, false)
    }

    /// `installs`: it replaces an app in its folder; else it only tells.
    fn with_updates(
        cx: &'a mut TestAppContext,
        samples: &[Sample],
        credentials: &str,
        life: u64,
        installs: bool,
    ) -> Self {
        let runtime = runtime();
        let aws = {
            let _inside = runtime.enter();
            Aws::new(life, false)
        };
        let clock = aws.clock.clone();
        let folder = tempfile::tempdir().unwrap();
        workspace(&folder.path().join("paguri"), samples);
        fs::create_dir(folder.path().join(".aws")).unwrap();
        fs::write(folder.path().join(".aws/credentials"), credentials).unwrap();
        let (asked, requests) = mpsc::unbounded_channel();
        let data = folder.path().join("paguri");
        let company = Company::new(&aws);
        let saml = company.saml(&data);
        let sts = Sts::new(&aws);
        let releases = Arc::new(Mutex::new("[]"));
        let told = releases.clone();
        let iam = sts.iam();
        let others: paguri_service::Source = Arc::new(move |_, session| {
            let (reply, answer) = oneshot::channel();
            asked.send((session, reply)).unwrap();
            Box::pin(async move { answer.await.unwrap_or(Err(refused())) })
        });
        let config = Config {
            folder: data.clone(),
            paths: Paths::new(None, None, folder.path()),
            program: std::env::current_exe().unwrap(),
            source: iam.source(saml.source(others)),
            sso: aws.sso(),
            saml,
            iam,
            updates: Some(Updates {
                running: "0.1.0".parse().unwrap(),
                client: Arc::new(Client::stand_in("us-east-1", move |request| {
                    let answer = match request.url.split_once("/download/v0.2.0/") {
                        Some((_, name)) => {
                            Answer::File(fs::read(format!("{UPDATE}{name}")).unwrap())
                        }
                        None => Answer::Ok((*told.lock().unwrap()).into()),
                    };
                    async { answer }
                })),
                install: installs.then(|| Install {
                    app: folder.path().join("paguri.app"),
                    program: "bin/paguri",
                    packed: "paguri.app",
                    package: "linux-x86_64.tar.gz".into(),
                }),
                key: include_str!("../../paguri_service/tests/fixtures/updates/test.pub"),
            }),
            now: Arc::new(move || clock.now()),
        };
        let (commands, runner) = prepare(config).unwrap();
        runtime.spawn(runner.run());
        let tray = Rc::new(Cell::new(true));
        let background = open(cx, Ok(commands), data, tray.clone());
        let (window, view) = window_of(cx, &background).expect("a window");
        let mut harness = Self {
            cx,
            window,
            view,
            background,
            tray,
            requests,
            runtime,
            folder,
            aws,
            company,
            sts,
            releases,
        };
        harness.settle();
        harness
    }

    /// Lets window and service answer each other until nothing is left to do.
    fn settle(&mut self) {
        for _ in 0..3 {
            self.cx.run_until_parked();
            // The keychain works on other threads; the clock stands still until they are done.
            self.runtime
                .block_on(async { tokio::time::sleep(Duration::from_millis(1)).await });
        }
        self.cx.run_until_parked();
        if let Some((window, view)) = window_of(self.cx, &self.background) {
            (self.window, self.view) = (window, view);
            draw(self.cx, window);
        }
    }

    /// Does something in the window and waits for what follows.
    fn act<R>(&mut self, f: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        let result = self.cx.update_window(self.window, |_, w, cx| {
            w.render_frame(cx);
            f(w, cx)
        });
        self.settle();
        result.unwrap()
    }

    fn press(&mut self, keys: &str) {
        for key in keys.split(' ') {
            self.act(|w, cx| w.press(key, cx));
        }
    }

    fn click(&mut self, label: &str) {
        self.act(|w, cx| {
            // Not by its place among the elements: dialogs that lie on each other share theirs.
            let at = w.find_by_label(label).bounds().center();
            w.pointer_move(at, None, cx);
            w.pointer_down(at, MouseButton::Left, cx);
            w.pointer_up(at, MouseButton::Left, cx);
        });
    }

    fn type_text(&mut self, text: &str) {
        self.act(|w, cx| w.input(text, cx));
    }

    fn has(&mut self, label: &str) -> bool {
        self.act(|w, _| !w.find_all_by_label(label).is_empty())
    }

    /// Alias and role of each row, in the order shown.
    fn rows(&mut self) -> Vec<String> {
        self.view.read_with(self.cx, |v, cx| {
            let rows = &v.table.read(cx).delegate().rows;
            let role = |s: &Session| paguri_core::list::Column::Role.text(s).to_owned();
            rows.iter()
                .map(|(s, _)| format!("{} {}", s.alias, role(s)))
                .collect()
        })
    }

    fn selected(&mut self) -> Option<String> {
        self.view.read_with(self.cx, |v, _| {
            let (session, _) = v.selected_session()?;
            let role = paguri_core::list::Column::Role.text(session);
            Some(format!("{} {role}", session.alias))
        })
    }

    /// Of the only session with this role.
    fn state(&mut self, role: &str) -> State {
        self.background.read_with(self.cx, |v, _| {
            let sessions = &v.snapshot.as_ref().unwrap().sessions;
            let is = |s: &Session| paguri_core::list::Column::Role.text(s) == role;
            sessions.iter().find(|(s, _)| is(s)).unwrap().1
        })
    }

    fn answer(&mut self, answer: Result<(), Error>) {
        let (_, reply) = self.requests.try_recv().expect("a session asked for keys");
        let keys = || {
            let ends_at = SystemTime::now() + Duration::from_secs(3600);
            Keys::new("ASIA1".into(), "s".into(), "t".into(), ends_at).unwrap()
        };
        let _ = reply.send(answer.map(|()| keys()));
        self.settle();
    }

    fn credentials(&self) -> String {
        fs::read_to_string(self.folder.path().join(".aws/credentials")).unwrap()
    }

    /// Profile and region of the only session with this role.
    fn profile_and_region(&mut self, role: &str) -> (String, String) {
        self.view.read_with(self.cx, |v, _| {
            let sessions = &v.snapshot.as_ref().unwrap().sessions;
            let is = |s: &Session| paguri_core::list::Column::Role.text(s) == role;
            let (session, _) = sessions.iter().find(|(s, _)| is(s)).unwrap();
            (session.profile.to_string(), session.region.clone())
        })
    }

    fn profiles(&mut self) -> Vec<String> {
        self.view.read_with(self.cx, |v, _| {
            v.profiles().iter().map(ToString::to_string).collect()
        })
    }

    /// The dialogs that closed leave.
    fn closed(&mut self) {
        self.later(Duration::from_secs(1));
    }

    fn dialog(&mut self) -> bool {
        self.closed();
        self.act(|w, cx| w.has_active_dialog(cx))
    }

    fn table_has_focus(&mut self) -> bool {
        let view = self.view.clone();
        self.act(move |w, cx| view.read(cx).table.focus_handle(cx).is_focused(w))
    }

    fn messages(&mut self) -> usize {
        self.act(|w, cx| w.notifications(cx).len())
    }

    /// Lets time go by for the service and AWS.
    fn wait(&mut self, time: Duration) {
        self.runtime
            .block_on(async { tokio::time::sleep(time).await });
        self.settle();
    }

    /// The person answers in the browser.
    fn browser(&mut self, person: Person) {
        self.aws.change(|aws| aws.person = person);
        self.wait(Duration::from_secs(3));
        // The dialog leaves.
        self.later(Duration::from_secs(1));
    }

    fn form(&mut self) -> Option<Entity<Form>> {
        self.view.read_with(self.cx, |v, _| {
            v.form.as_ref().map(|(_, form)| form.clone())
        })
    }

    fn integration_id(&mut self) -> IntegrationId {
        self.view.read_with(self.cx, |v, _| {
            let (integration, _) = &v.snapshot.as_ref().unwrap().integrations[0];
            integration.id()
        })
    }

    /// The person presses something in a notification of the system.
    fn respond(&mut self, tag: &str, action: Option<&'static str>) {
        self.cx
            .simulate_system_notification_response(SystemNotificationResponse {
                tag: tag.to_owned().into(),
                action_id: action.map(Into::into),
            });
        self.settle();
    }

    /// Opens the menu of Example Corp.
    fn integration_menu(&mut self, state: &str) {
        self.click(&format!("Example Corp, {state}"));
    }

    fn later(&mut self, time: Duration) {
        self.cx.background_executor.advance_clock(time);
        self.settle();
    }
}

fn refused() -> Error {
    paguri_aws::Error::AccessDenied.into()
}

fn open(
    cx: &mut TestAppContext,
    commands: Result<Commands, Error>,
    folder: PathBuf,
    tray: Rc<Cell<bool>>,
) -> Entity<Background> {
    let background = cx.update(|cx| {
        gpui_kit::init(cx);
        theme::install(cx);
        bind_keys(cx);
        cx.set_app_identity("dev.shoal.Paguri", "Paguri");
        // Animations follow the clock of the computer, not that of the test.
        cx.set_reduce_motion(true);
        let has_tray = Rc::new(move |_: &App| Task::ready(tray.get()));
        let background = Background::new(commands, folder, has_tray, cx);
        background.update(cx, |b, cx| b.open(cx));
        background
    });
    cx.run_until_parked();
    background
}

fn window_of(
    cx: &mut TestAppContext,
    background: &Entity<Background>,
) -> Option<(AnyWindowHandle, Entity<MainWindow>)> {
    cx.update(|cx| {
        background.update(cx, |b, cx| {
            b.in_window(cx, |_, window, cx| (window.window_handle(), cx.entity()))
        })
    })
}

fn draw(cx: &mut TestAppContext, window: AnyWindowHandle) {
    let drawn = cx.update_window(window, |_, w, cx| w.render_frame(cx));
    drawn.unwrap();
}

// Story 1: see and start sessions.

#[gpui_kit::test]
fn a_double_click_starts_and_stops(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    assert_eq!(
        app.rows(),
        ["Shop ReadOnly", "Shop Admin", "Billing Audit", "CI User "]
    );
    assert!(app.has("Shop, Admin, AWS Single Sign-On, shop-prod, ap-southeast-1, Inactive"));

    app.act(|w, cx| w.double_click(("row", 1usize), cx));
    assert_eq!(app.state("Admin"), State::Pending);
    assert_eq!(app.rows()[1], "Shop Admin", "stays until it is active");
    assert!(app.has("Shop, Admin, AWS Single Sign-On, shop-prod, ap-southeast-1, Starting"));

    app.answer(Ok(()));
    assert_eq!(app.state("Admin"), State::Active);
    assert_eq!(app.state("ReadOnly"), State::Inactive, "the same alias");
    assert_eq!(app.rows()[0], "Shop Admin", "active ones are at the top");
    assert_eq!(app.selected().unwrap(), "Shop Admin");
    assert!(app.has("Shop, Admin, AWS Single Sign-On, shop-prod, ap-southeast-1, Active"));

    app.act(|w, cx| w.double_click(("row", 0usize), cx));
    assert_eq!(app.state("Admin"), State::Inactive);
    assert_eq!(app.selected().unwrap(), "Shop Admin");
}

#[gpui_kit::test]
fn a_double_click_on_the_icon_counts_once(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.act(|w, cx| w.double_click(("start", 2usize), cx));
    assert_eq!(app.state("Audit"), State::Pending);
    assert_eq!(app.selected(), None);
    app.act(|w, cx| w.click(("start", 2usize), cx));
    assert_eq!(app.state("Audit"), State::Inactive, "a pending one stops");
}

#[gpui_kit::test]
fn the_bar_acts_on_the_selected_session(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    assert!(app.act(|w, _| w.try_find("action-bar").is_none()));
    app.act(|w, cx| w.click(("row", 2usize), cx));
    app.act(|w, cx| w.within("action-bar").click("start", cx));
    app.answer(Ok(()));
    assert_eq!(app.state("Audit"), State::Active);
    app.act(|w, _| {
        assert!(
            w.within("action-bar")
                .try_find_by_label("Stop Session")
                .is_some()
        )
    });

    app.act(|w, cx| w.within("action-bar").click("start", cx));
    assert_eq!(app.state("Audit"), State::Inactive);
}

#[gpui_kit::test]
fn deleting_asks_first(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.act(|w, cx| w.click(("row", 3usize), cx));
    app.act(|w, cx| w.within("action-bar").click("delete", cx));
    assert!(app.has("Delete CI User?"));
    app.click("Cancel");
    app.later(Duration::from_secs(1));
    assert_eq!(app.rows().len(), 4);
    assert!(!app.has("Delete CI User?"));

    app.act(|w, cx| w.within("action-bar").click("delete", cx));
    app.click("Delete");
    app.later(Duration::from_secs(1));
    assert_eq!(app.rows(), ["Shop ReadOnly", "Shop Admin", "Billing Audit"]);
    assert_eq!(app.selected(), None);
    assert!(app.act(|w, _| w.try_find("action-bar").is_none()));
}

#[gpui_kit::test]
fn a_right_click_selects_and_opens_the_menu(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.act(|w, cx| w.right_click(("row", 1usize), cx));
    assert_eq!(app.selected().unwrap(), "Shop Admin");
    for shown in ["Start Session", "Pin Session", "Delete Session"] {
        assert!(app.has(shown), "{shown}");
    }
    assert!(!app.has("Edit Session"));
    app.press("down enter");
    assert_eq!(app.state("Admin"), State::Pending);
    assert!(app.view.read_with(app.cx, |v, _| v.menu.is_none()));
    assert!(app.table_has_focus());
}

// Story 2: find a session.

#[gpui_kit::test]
fn typing_leaves_what_matches(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.act(|w, cx| w.click(("row", 3usize), cx));
    app.press("secondary-f");
    for (text, rows) in [
        ("BILL", &["Billing Audit"][..]),
        ("readonly", &["Shop ReadOnly"]),
        ("us-west", &["CI User "]),
        ("shop-prod admin", &["Shop Admin"]),
    ] {
        app.type_text(text);
        assert_eq!(app.rows(), rows, "{text}");
        app.press("escape");
        assert_eq!(app.rows().len(), 4);
    }
    assert_eq!(app.selected(), None, "it was not shown for a while");

    app.type_text("nothing");
    assert!(app.has("No sessions match “nothing”"));
    app.click("Clear search");
    assert_eq!(app.rows().len(), 4);
}

#[gpui_kit::test]
fn a_column_name_sorts(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.act(|w, cx| w.click(("start", 1usize), cx));
    app.answer(Ok(()));
    let active = "Shop Admin";
    app.click("Sort by Session");
    assert_eq!(
        app.rows(),
        [active, "Billing Audit", "CI User ", "Shop ReadOnly"]
    );
    app.click("Sort by Session");
    assert_eq!(
        app.rows(),
        [active, "Shop ReadOnly", "CI User ", "Billing Audit"]
    );
    app.click("Sort by Session");
    assert_eq!(
        app.rows(),
        [active, "Shop ReadOnly", "Billing Audit", "CI User "]
    );
}

#[gpui_kit::test]
fn pins(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.act(|w, cx| w.double_click(("row", 0usize), cx));
    app.answer(Ok(()));
    app.act(|w, cx| w.within("action-bar").click("pin", cx));
    app.click("Pinned");
    assert_eq!(app.rows(), ["Shop ReadOnly", "Billing Audit"]);
    assert_eq!(app.state("ReadOnly"), State::Active, "goes on");

    for _ in 0..2 {
        app.act(|w, cx| w.right_click(("row", 0usize), cx));
        app.press("down down down down down down enter");
    }
    assert!(app.rows().is_empty());
    assert!(app.has("No pinned sessions. Pin one from its menu."));
    assert_eq!(app.selected(), None);
    app.click("All Sessions");
    assert_eq!(app.rows().len(), 4);
}

// Story 3: first run.

#[gpui_kit::test]
fn an_empty_workspace_says_what_to_do(cx: &mut TestAppContext) {
    let mut app = Harness::with(cx, &[], "");
    app.act(|w, _| {
        assert!(w.try_find("first-integration").is_some());
        assert!(w.try_find("first-session").is_some());
        assert!(w.find_all_by_label("Sessions").is_empty(), "no table");
    });
}

#[gpui_kit::test]
fn says_why_there_is_no_service(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("workspace.json");
    let error = paguri_core::Error::NewerWorkspace { path };
    let tray = Rc::new(Cell::new(true));
    let background = open(cx, Err(error.into()), folder.path().into(), tray);
    let (window, _) = window_of(cx, &background).unwrap();
    draw(cx, window);
    let checked = cx.update_window(window, |_, w, _| {
        assert!(w.try_find("problem").is_some());
        assert!(w.try_find("first-integration").is_none());
    });
    checked.unwrap();
}

// Story 4: only the keyboard.

#[gpui_kit::test]
fn everything_by_keyboard(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.press("secondary-f");
    app.type_text("shop");
    app.press("down");
    assert!(app.table_has_focus());
    assert_eq!(app.selected().unwrap(), "Shop ReadOnly");
    app.press("right left down");
    assert_eq!(app.selected().unwrap(), "Shop Admin");
    app.press("enter");
    app.answer(Ok(()));
    assert_eq!(app.state("Admin"), State::Active);
    app.press("enter");
    assert_eq!(app.state("Admin"), State::Inactive);

    // Start, Change, Open Web Console, Create Chained Session, Copy, Pin, Delete.
    for key in ["shift-f10", "menu"] {
        app.press(&format!("{key} down down down down down down enter"));
        assert!(app.table_has_focus());
    }
    let pinned = |app: &mut Harness| app.act(|w, _| w.find_all_by_label("Unpin Session").len());
    assert_eq!(pinned(&mut app), 0, "pinned and unpinned");

    // `Enter` on the question is Cancel until Tab went to Delete.
    app.press("shift-f10 down down down down down down down enter");
    assert!(app.has("Delete Shop?"));
    app.press("enter");
    app.later(Duration::from_secs(1));
    assert_eq!(app.rows().len(), 2);
    assert!(app.table_has_focus());
    app.press("shift-f10 down down down down down down down enter tab enter");
    app.later(Duration::from_secs(1));
    assert_eq!(app.rows(), ["Shop ReadOnly"]);

    app.press("escape");
    assert_eq!(app.selected(), None);
}

#[gpui_kit::test]
fn tab_goes_through_what_works(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.act(|w, cx| w.click(("row", 0usize), cx));
    let mut stops = Vec::new();
    loop {
        let now = app.act(|w, cx| w.focused(cx)).expect("a focus");
        if stops.contains(&now) {
            assert_eq!(stops[0], now, "goes around");
            break;
        }
        stops.push(now);
        app.press("tab");
    }
    // Sidebar button, Add Session, filter, search, sync, options, two sections, +, one integration, Add Integration,
    // the arrow of the segments, five column names, columns, table, start, web console, region, profile, pin, delete.
    assert_eq!(stops.len(), 25);
}

#[gpui_kit::test]
fn a_column_name_and_a_section_by_keyboard(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    // Over Sync and Options.
    app.press("secondary-f tab tab tab");
    app.press("tab enter");
    assert_eq!(app.rows(), ["Billing Audit"], "Pinned");
    app.press("shift-tab space");
    assert_eq!(app.rows().len(), 4);
    // Over Pinned, +, the integration, Add Integration and the arrow of the segments.
    app.press("tab tab tab tab tab tab tab enter");
    assert_eq!(app.rows()[0], "Billing Audit", "sorted by the first column");
}

// Messages.

#[gpui_kit::test]
fn an_error_stays_until_it_is_closed(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    for _ in 0..2 {
        app.act(|w, cx| w.double_click(("row", 0usize), cx));
        app.answer(Err(refused()));
        assert_eq!(app.state("ReadOnly"), State::Inactive);
        app.later(Duration::from_secs(1));
        assert_eq!(app.messages(), 1, "the second replaces the first");
    }
    app.later(Duration::from_secs(60));
    assert_eq!(app.messages(), 1);
    // The last stop of the window, so the one before its first.
    app.press("secondary-f shift-tab shift-tab shift-tab shift-tab enter");
    app.later(Duration::from_secs(1));
    assert_eq!(app.messages(), 0);
}

#[gpui_kit::test]
fn a_warning_leaves(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.aws.change(|aws| aws.person = Person::Waits);
    app.click("Sync");
    // Nobody answers.
    app.wait(Duration::from_secs(660));
    assert_eq!(app.messages(), 1);
    app.later(Duration::from_secs(6));
    app.later(Duration::from_secs(1));
    assert_eq!(app.messages(), 0);
}

// Layout.

#[gpui_kit::test]
fn the_sidebar_is_kept(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    let folder = app.folder.path().join("paguri");
    app.click("Hide sidebar");
    assert!(app.act(|w, _| w.try_find("sidebar-lines").is_none()));
    assert!(Layout::load(&folder).sidebar, "not yet");
    app.later(Duration::from_millis(600));
    let layout = Layout::load(&folder);
    assert!(!layout.sidebar);
    assert!(layout.place.is_some());

    let background = open(app.cx, Err(refused()), folder, app.tray.clone());
    let (window, _) = window_of(app.cx, &background).unwrap();
    draw(app.cx, window);
    let checked = app.cx.update_window(window, |_, w, _| {
        assert!(w.try_find("sidebar-lines").is_none());
        assert!(w.try_find_by_label("Show sidebar").is_some());
    });
    checked.unwrap();
}

// 005, story 1: add an integration.

const PAGE: &str = "https://example.awsapps.com/start/#/device";

fn fill_form(app: &mut Harness, alias: &str, url: &str) {
    app.type_text(alias);
    app.press("tab");
    app.type_text(url);
}

#[gpui_kit::test]
fn adds_an_integration(cx: &mut TestAppContext) {
    let mut app = Harness::with(cx, &[], "");
    app.aws.change(|aws| aws.person = Person::Waits);
    app.act(|w, cx| w.click("first-integration", cx));
    assert!(app.has("Add New Integration"));
    fill_form(
        &mut app,
        "Example Labs",
        "https://example.awsapps.com/start/#/",
    );
    app.press("enter");
    assert!(app.form().is_none(), "the login window took its place");
    assert!(app.act(|w, _| w.try_find("log-in").is_some()));
    assert_eq!(app.cx.opened_url().as_deref(), Some(PAGE));
    assert!(app.has("Example Labs, busy"));

    app.browser(Person::Allows);
    assert!(app.act(|w, _| w.try_find("log-in").is_none()));
    assert_eq!(app.rows(), ["Shop Production ReadOnlyAccess"]);
    assert!(app.has("Example Labs, logged in"));
    assert_eq!(app.messages(), 0);
}

#[gpui_kit::test]
fn the_form_says_what_is_wrong(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.act(|w, cx| w.within("sidebar-lines").click("add-integration", cx));
    app.press("enter");
    let wrong = |app: &mut Harness| {
        let form = app.form().expect("the form");
        form.read_with(app.cx, |f, _| (f.wrong_alias.clone(), f.wrong_url.clone()))
    };
    let (alias, url) = wrong(&mut app);
    assert!(alias.is_some() && url.is_some());
    fill_form(&mut app, "Example Labs", "http://example.com");
    assert_eq!(wrong(&mut app), (None, None), "goes when the field changes");
    app.click("Add integration");
    let (alias, url) = wrong(&mut app);
    assert!(alias.is_none() && url.is_some());
    assert_eq!(app.aws.asked_for(""), 0, "AWS was not asked");
}

#[gpui_kit::test]
fn a_wrong_portal_keeps_what_was_typed(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.aws.change(|aws| aws.portal = false);
    app.act(|w, cx| w.within("sidebar-lines").click("add-integration", cx));
    fill_form(
        &mut app,
        "Example Labs",
        "https://example.awsapps.com/start",
    );
    app.press("enter");
    let form = app.form().expect("it stays");
    form.read_with(app.cx, |form, cx| {
        let text = "No portal at this address. Check the URL and the region.";
        assert_eq!(form.wrong_url.as_deref(), Some(text));
        assert_eq!(form.alias.read(cx).value(), "Example Labs");
        assert!(!form.busy);
    });
    app.aws.change(|aws| {
        aws.portal = true;
        aws.online = false;
    });
    app.press("enter");
    app.wait(Duration::from_secs(60));
    form.read_with(app.cx, |form, _| {
        assert!(form.wrong_url.is_none() && form.problem.is_some());
    });
    app.press("escape");
    app.later(Duration::from_secs(1));
    assert!(app.form().is_none());
    assert!(!app.has("Example Labs, logged out"));
    assert_eq!(app.messages(), 0);
}

#[gpui_kit::test]
fn a_login_can_be_cancelled_and_denied(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.aws.change(|aws| aws.person = Person::Waits);
    app.click("Sync");
    assert!(app.act(|w, _| w.try_find("log-in").is_some()));
    app.press("escape");
    app.later(Duration::from_secs(1));
    assert!(app.act(|w, _| w.try_find("log-in").is_none()));
    assert!(app.has("Example Corp, logged out"));
    assert_eq!(app.messages(), 0, "the person knows");

    app.click("Sync");
    app.click("Open the page again");
    assert!(app.act(|w, _| w.try_find("log-in").is_some()));
    app.browser(Person::Denies);
    assert!(app.act(|w, _| w.try_find("log-in").is_none()));
    assert_eq!(app.messages(), 1);
}

// 005, story 2: sync.

#[gpui_kit::test]
fn sync_needs_an_integration(cx: &mut TestAppContext) {
    let mut app = Harness::with(cx, &[], "");
    let id = app.integration_id();
    app.view
        .read_with(app.cx, |v, _| v.send(Command::DeleteIntegration(id)));
    app.settle();
    app.click("Sync");
    assert_eq!(app.aws.asked_for(""), 0);
}

#[gpui_kit::test]
fn the_menu_of_an_integration_by_keyboard(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    // Over Sync, Options, two sections and +.
    app.press("secondary-f tab tab tab tab tab tab");
    for key in ["enter", "space", "shift-f10", "menu"] {
        app.press(key);
        assert!(app.has("Logout"), "{key}");
        app.press("escape");
        assert!(!app.has("Logout"), "{key}");
    }
    app.press("shift-f10 down enter");
    app.browser(Person::Allows);
    assert!(app.has("Example Corp, logged in"));
    let samples = "those of the workspace are not in AWS";
    assert_eq!(app.rows().len(), 2, "{samples}");
    app.press("enter");
    assert!(app.has("Logout"), "the focus is where it was");
}

#[gpui_kit::test]
fn a_sync_that_failed_says_so(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.click("Sync");
    app.browser(Person::Allows);
    app.aws.change(|aws| aws.online = false);
    let rows = app.rows();
    app.click("Sync");
    app.wait(Duration::from_secs(60));
    assert_eq!(app.messages(), 1);
    assert_eq!(app.rows(), rows);
}

// 005, story 3: the end of a login.

#[gpui_kit::test]
fn a_start_logs_in(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.aws.change(|aws| {
        aws.person = Person::Waits;
        aws.roles = vec![("Shop", common::ACCOUNT, "ReadOnly")];
    });
    app.act(|w, cx| w.double_click(("row", 0usize), cx));
    app.answer(Err(paguri_aws::Error::NotSignedIn.into()));
    assert!(app.act(|w, _| w.try_find("log-in").is_some()));
    assert_eq!(app.messages(), 0);
    app.browser(Person::Allows);
    app.answer(Ok(()));
    assert_eq!(app.state("ReadOnly"), State::Active);
}

/// One session is active and the login has ten minutes left.
fn login_ends<'a>(cx: &'a mut TestAppContext) -> Harness<'a> {
    let mut app = Harness::with_login(cx, &SAMPLES, "", 600);
    app.aws
        .change(|aws| aws.roles = vec![("Shop", common::ACCOUNT, "ReadOnly")]);
    app.click("Sync");
    app.browser(Person::Allows);
    let row = app.rows().iter().position(|r| r == "Shop ReadOnly");
    app.act(|w, cx| w.double_click(("row", row.unwrap()), cx));
    app.answer(Ok(()));
    // The service looks at the clock from time to time.
    app.wait(Duration::from_secs(10));
    app
}

#[gpui_kit::test]
fn says_when_a_login_ends(cx: &mut TestAppContext) {
    let mut app = login_ends(cx);
    let tag = format!("login-{}", app.integration_id().number());
    let shown = app.cx.shown_system_notifications();
    let [shown] = &shown[..] else {
        panic!("{shown:?}");
    };
    assert_eq!(shown.tag, tag);
    let title = shown.title.to_string();
    assert!(title.starts_with("Example Corp: login ends at "), "{title}");
    assert_eq!(shown.body, "1 active session will stop.");
    assert_eq!(app.messages(), 1);
    app.later(Duration::from_secs(60));
    assert_eq!(app.messages(), 1, "it stays");

    // The first login had nothing to take back, but it does not know that.
    let before = app.cx.dismissed_system_notifications().len();
    // A login that is cancelled takes nothing away, one that works does.
    app.aws.change(|aws| aws.person = Person::Waits);
    app.respond(&tag, Some("later"));
    assert!(app.act(|w, _| w.try_find("log-in").is_none()));
    app.respond(&tag, Some("log-in"));
    assert!(app.act(|w, _| w.try_find("log-in").is_some()));
    app.press("escape");
    app.later(Duration::from_secs(1));
    assert_eq!(app.messages(), 1);
    assert_eq!(app.cx.dismissed_system_notifications().len(), before);
    app.aws.change(|aws| aws.life = HOUR);
    app.respond(&tag, Some("log-in"));
    app.browser(Person::Allows);
    app.later(Duration::from_secs(1));
    assert_eq!(app.messages(), 0);
    assert_eq!(app.cx.dismissed_system_notifications().len(), before + 1);
    assert!(app.cx.delivered_system_notifications().is_empty());
    assert_eq!(app.state("ReadOnly"), State::Active);
}

#[gpui_kit::test]
fn says_that_a_login_ended(cx: &mut TestAppContext) {
    let mut app = login_ends(cx);
    app.wait(Duration::from_secs(660));
    assert_eq!(app.state("ReadOnly"), State::Inactive);
    assert!(app.has("Example Corp, logged out"));
    let shown = app.cx.shown_system_notifications();
    let last = shown.last().unwrap();
    assert_eq!(last.title, "Example Corp: login ended");
    assert_eq!(last.body, "Shop stopped.");
    app.later(Duration::from_secs(1));
    assert_eq!(app.messages(), 1, "in place of the one before");
    app.aws.change(|aws| aws.person = Person::Waits);
    app.click("Log in");
    assert!(app.act(|w, _| w.try_find("log-in").is_some()));
}

// 005, story 4: rename and leave.

#[gpui_kit::test]
fn renames_an_integration(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.integration_menu("logged out");
    app.click("Edit");
    assert!(app.has("Edit Integration"));
    app.press("secondary-a");
    app.type_text("Example Labs");
    app.press("enter");
    app.later(Duration::from_secs(1));
    assert!(app.form().is_none());
    assert!(app.has("Example Labs, logged out"));
    assert_eq!(app.aws.asked_for(""), 0);
}

#[gpui_kit::test]
fn logs_out_and_back_in(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.click("Sync");
    app.browser(Person::Allows);
    app.integration_menu("logged in");
    app.click("Logout");
    assert!(app.has("Example Corp, logged out"));
    assert_eq!(app.rows(), ["CI User "], "only that of no integration");
    app.click("Sync");
    app.browser(Person::Allows);
    assert_eq!(app.rows().len(), 2);
    app.aws.change(|aws| aws.online = false);
    app.integration_menu("logged in");
    app.click("Logout");
    app.wait(Duration::from_secs(60));
    assert_eq!(app.messages(), 1, "AWS was not told");
}

#[gpui_kit::test]
fn deleting_an_integration_asks_first(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    for (button, left) in [("Cancel", 4), ("Delete", 1)] {
        app.integration_menu("logged out");
        app.click("Delete");
        assert!(app.has("Delete Example Corp?"));
        assert!(app.view.read_with(app.cx, |v, _| v.menu.is_none()));
        app.click(button);
        app.later(Duration::from_secs(1));
        assert_eq!(app.rows().len(), left);
    }
    assert!(!app.has("Example Corp, logged out"));
}

// 006, story 4: a name that is in the AWS files already.

const THEIRS: &str = "[billing]\naws_access_key_id = theirs\n";

#[gpui_kit::test]
fn a_profile_of_somebody_else_is_left_alone(cx: &mut TestAppContext) {
    let mut app = Harness::with(cx, &SAMPLES, THEIRS);
    for key in ["enter", "escape"] {
        app.act(|w, cx| w.double_click(("row", 2usize), cx));
        assert!(app.requests.is_empty(), "asks before it gets keys");
        assert!(app.has("Replace billing?"));
        assert_eq!(app.state("Audit"), State::Inactive);
        app.press(key);
        assert!(!app.dialog(), "{key}");
        assert!(app.requests.is_empty(), "{key} is Cancel");
    }
    assert_eq!(app.credentials(), THEIRS);
    assert_eq!(app.messages(), 0);
    assert!(app.table_has_focus());
}

#[gpui_kit::test]
fn replaces_and_keeps_a_copy(cx: &mut TestAppContext) {
    let mut app = Harness::with(cx, &SAMPLES, THEIRS);
    app.act(|w, cx| w.double_click(("row", 2usize), cx));
    // Written by somebody while the question was open: the answer was about something else.
    let later = THEIRS.replace("theirs", "later");
    let file = app.folder.path().join(".aws/credentials");
    fs::write(&file, &later).unwrap();
    app.click("Replace");
    assert!(app.requests.is_empty());
    app.closed();
    assert!(app.has("Replace billing?"), "asks again");

    app.press("shift-tab enter");
    app.answer(Ok(()));
    assert!(!app.dialog());
    assert_eq!(app.state("Audit"), State::Active);
    assert!(
        app.credentials()
            .starts_with("[billing]\naws_access_key_id = ASIA1")
    );
    let copy = file.with_extension("before-paguri");
    assert_eq!(fs::read_to_string(copy).unwrap(), later);
}

#[gpui_kit::test]
fn a_second_question_takes_the_place_of_the_first(cx: &mut TestAppContext) {
    let mut app = Harness::with(cx, &SAMPLES, THEIRS);
    let id = app.view.read_with(app.cx, |v, _| {
        let sessions = &v.snapshot.as_ref().unwrap().sessions;
        sessions[2].0.id()
    });
    for _ in 0..2 {
        app.view.read_with(app.cx, |v, _| v.toggle(id));
        app.settle();
    }
    app.closed();
    app.press("escape");
    assert!(!app.dialog());
}

// 006, story 1: another profile or region.

#[gpui_kit::test]
fn a_session_gets_a_new_profile(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.act(|w, cx| w.double_click(("row", 2usize), cx));
    app.answer(Ok(()));
    let row = app
        .rows()
        .iter()
        .position(|r| r == "Billing Audit")
        .unwrap();
    app.act(|w, cx| w.right_click(("row", row), cx));
    app.press("down down right enter");
    assert!(app.has("Change Named Profile"));
    // The last one is there whatever is searched for.
    app.press("enter");
    app.type_text("nothing like it");
    app.press("down enter");
    let wrong = |app: &mut Harness| {
        app.view.read_with(app.cx, |v, cx| {
            let (_, change) = v.change.as_ref().expect("the dialog");
            change.read(cx).wrong(cx)
        })
    };
    app.press("enter");
    assert_eq!(wrong(&mut app).as_deref(), Some("A profile needs a name."));
    app.type_text("team new");
    assert_eq!(wrong(&mut app), None, "goes when the field changes");
    app.click("Change");
    assert!(wrong(&mut app).is_some());
    app.press("secondary-a");
    app.type_text(" team/new ");
    app.press("enter");
    assert!(!app.dialog());
    assert!(app.table_has_focus());
    assert_eq!(app.state("Audit"), State::Pending, "it restarts");
    assert_eq!(app.credentials(), "");
    app.answer(Ok(()));
    assert!(app.credentials().starts_with("[team/new]\n"));
    assert_eq!(app.profile_and_region("Audit").0, "team/new");
}

#[gpui_kit::test]
fn a_session_gets_a_profile_of_the_list(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.act(|w, cx| w.click(("row", 0usize), cx));
    app.act(|w, cx| w.within("action-bar").click("change-profile", cx));
    // `Enter` opens the list. By name after default: billing, ci, shop-prod.
    app.press("enter");
    app.type_text("BILL");
    app.press("enter");
    assert_eq!(app.profile_and_region("ReadOnly").0, "shop-prod", "not yet");
    app.click("Change");
    assert!(!app.dialog());
    assert_eq!(app.profile_and_region("ReadOnly").0, "billing");

    // No difference, and three ways to leave.
    app.act(|w, cx| w.within("action-bar").click("change-profile", cx));
    app.click("Change");
    assert!(!app.dialog());
    for leave in ["escape", "tab tab enter"] {
        app.act(|w, cx| w.within("action-bar").click("change-profile", cx));
        app.press("enter up enter");
        app.press(leave);
        assert!(!app.dialog(), "{leave}");
        assert_eq!(app.profile_and_region("ReadOnly").0, "billing");
    }
    assert_eq!(app.messages(), 0);
    assert_eq!(app.profiles(), ["default", "billing", "ci", "shop-prod"]);
}

#[gpui_kit::test]
fn a_session_gets_another_region(cx: &mut TestAppContext) {
    let samples = [("Shop", "Admin", "shop-prod", "xx-future-1", true)];
    let mut app = Harness::with(cx, &samples, "");
    app.act(|w, cx| w.double_click(("row", 0usize), cx));
    app.answer(Ok(()));
    app.act(|w, cx| w.within("action-bar").click("change-region", cx));
    app.click("Change");
    assert!(!app.dialog());
    let now = app.profile_and_region("Admin").1;
    assert_eq!(
        now, "xx-future-1",
        "it is not in the list, but it is chosen"
    );
    assert_eq!(app.state("Admin"), State::Active);

    app.press("shift-f10 down down right down enter");
    assert!(app.has("Change Region"));
    app.press("enter");
    app.type_text("eu-west-1");
    app.press("enter tab enter");
    assert!(!app.dialog());
    app.answer(Ok(()));
    assert_eq!(app.profile_and_region("Admin").1, "eu-west-1");
    assert!(app.credentials().contains("region = eu-west-1"));
    assert!(app.view.read_with(app.cx, |v, _| {
        v.snapshot.as_ref().unwrap().sessions[0].0.pinned
    }));
}

#[gpui_kit::test]
fn a_session_that_goes_takes_its_dialog_along(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.act(|w, cx| w.click(("row", 0usize), cx));
    app.act(|w, cx| w.within("action-bar").click("change-profile", cx));
    app.view.read_with(app.cx, |v, _| {
        v.send(Command::DeleteSession(v.selected.unwrap()));
    });
    app.settle();
    assert!(!app.dialog());
}

// 006, story 2: two sessions with one profile.

#[gpui_kit::test]
fn says_which_session_stopped(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.act(|w, cx| w.double_click(("row", 0usize), cx));
    app.answer(Ok(()));
    app.act(|w, cx| w.double_click(("row", 1usize), cx));
    assert_eq!(app.messages(), 0, "the first goes on until there are keys");
    app.answer(Ok(()));
    assert_eq!(app.state("ReadOnly"), State::Inactive);
    assert_eq!(app.state("Admin"), State::Active);
    assert_eq!(app.messages(), 1);
    app.later(Duration::from_secs(6));
    app.later(Duration::from_secs(1));
    assert_eq!(app.messages(), 0, "it leaves");
}

// 006, story 3: Options.

fn open_profiles(app: &mut Harness) {
    app.click("Options");
    app.click("Profiles");
}

#[gpui_kit::test]
fn options_open_and_close(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    for leave in ["escape", "Done"] {
        // Over Sync.
        app.press("secondary-f tab tab enter");
        assert!(app.has("AWS Region"), "opens with General");
        match leave {
            "Done" => app.click("Done"),
            key => app.press(key),
        }
        assert!(!app.dialog(), "{leave}");
        assert!(!app.has("AWS Region"));
    }
}

#[gpui_kit::test]
fn a_default_region_applies_at_once(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.click("Options");
    app.click("AWS Region");
    app.type_text("eu-west-1");
    app.press("enter");
    let region = |app: &mut Harness| {
        app.view.read_with(app.cx, |v, _| {
            v.snapshot.as_ref().unwrap().default_region.clone()
        })
    };
    assert_eq!(region(&mut app), "eu-west-1");
    assert_eq!(app.profile_and_region("Audit").1, "us-east-1");
    assert!(app.has("Done"), "stays open");
}

// 009

impl Harness<'_> {
    /// What applies, and what Options shows.
    fn method(&mut self) -> Method {
        let method = self
            .view
            .read_with(self.cx, |v, _| v.snapshot.as_ref().unwrap().method);
        let shown = self.act(|w, _| w.find_by_label("Method").value().map(ToOwned::to_owned));
        let expected = match method {
            Method::CredentialFile => "credential-file-method",
            Method::CredentialProcess => "credential-process-method",
        };
        assert_eq!(shown.as_deref(), Some(expected));
        method
    }

    fn set_method(&mut self, method: Method) {
        self.send(Command::SetMethod(method));
    }
}

#[gpui_kit::test]
fn another_method_applies_at_once_when_nothing_runs(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.click("Options");
    assert_eq!(app.method(), Method::CredentialFile);
    app.click("Method");
    app.press("down enter");
    assert_eq!(app.method(), Method::CredentialProcess);
    assert!(app.has("Done") && !app.has("Change the method?"));
    // The one that is chosen already.
    app.click("Method");
    app.press("enter");
    assert_eq!(app.method(), Method::CredentialProcess);
}

#[gpui_kit::test]
fn another_method_asks_before_it_stops_sessions(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.start("ReadOnly");
    app.answer(Ok(()));
    app.start("Audit");
    let states = |app: &mut Harness| (app.state("ReadOnly"), app.state("Audit"));
    assert_eq!(states(&mut app), (State::Active, State::Pending));
    app.click("Options");
    // General, IdP Url, Profiles, AWS Region, Method.
    app.press("tab tab tab tab");
    for keys in ["enter", "escape"] {
        app.press("enter down enter");
        assert!(app.has("Change the method?"));
        app.press(keys);
        app.closed();
        assert!(app.has("Done") && !app.has("Change the method?"), "{keys}");
        assert_eq!(app.method(), Method::CredentialFile, "{keys} is Cancel");
        assert_eq!(states(&mut app), (State::Active, State::Pending));
    }
    app.press("enter down enter tab enter");
    app.closed();
    assert_eq!(app.method(), Method::CredentialProcess);
    assert_eq!(states(&mut app), (State::Inactive, State::Inactive));
    assert_eq!(app.credentials(), "");
}

#[gpui_kit::test]
fn asks_before_it_takes_a_profile_out(cx: &mut TestAppContext) {
    let mut app = Harness::with(cx, &SAMPLES, THEIRS);
    app.set_method(Method::CredentialProcess);
    app.act(|w, cx| w.double_click(("row", 2usize), cx));
    assert!(app.has("Replace billing?"));
    app.click("Replace");
    assert_eq!(app.credentials(), THEIRS, "not before there are keys");
    app.answer(Ok(()));
    assert_eq!(app.state("Audit"), State::Active);
    assert_eq!(app.credentials(), "");
    let config = fs::read_to_string(app.folder.path().join(".aws/config")).unwrap();
    assert!(config.starts_with("[profile billing]\n"));
}

#[gpui_kit::test]
fn profiles_by_keyboard(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.click("Options");
    app.press("tab tab enter");
    // The field, Add, two buttons for billing, Rename ci.
    app.press("tab tab tab tab tab space");
    app.press("secondary-a");
    app.type_text("build");
    app.press("enter");
    assert_eq!(app.profiles(), ["default", "billing", "build", "shop-prod"]);
    // Add, two buttons for billing, Rename build, Delete build.
    let delete = "tab tab tab tab tab enter";
    app.press(delete);
    assert!(app.has("Delete build?"));
    app.press("enter");
    app.closed();
    assert_eq!(app.profiles().len(), 4, "Cancel has the focus");
    app.press(delete);
    app.press("tab enter");
    app.closed();
    assert_eq!(app.profiles(), ["default", "billing", "shop-prod"]);
    // The focus is in the field.
    app.type_text("team");
    app.press("enter");
    assert_eq!(app.profiles().len(), 4);
    // Add, and two buttons for each of three.
    app.press("tab tab tab tab tab tab tab tab");
    app.press("enter");
    assert!(!app.dialog());
}

#[gpui_kit::test]
fn a_line_with_the_focus_is_scrolled_into_view(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    for n in 10..40 {
        let name = ProfileName::new(format!("z{n}")).unwrap();
        app.view
            .read_with(app.cx, |v, _| v.send(Command::AddProfile(name)));
    }
    open_profiles(&mut app);
    // Back over IdP Url, General, × and Done.
    app.press("shift-tab shift-tab shift-tab shift-tab shift-tab");
    app.act(|w, _| {
        let last = w.find_by_label("Delete z39").bounds();
        let done = w.find_by_label("Done").bounds();
        assert!(last.bottom() < done.top(), "{last:?} {done:?}");
    });
    app.press("enter");
    assert!(app.has("Delete z39?"));
}

#[gpui_kit::test]
fn adds_and_renames_profiles(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.act(|w, cx| w.double_click(("row", 1usize), cx));
    app.answer(Ok(()));
    open_profiles(&mut app);
    assert!(!app.has("Rename default") && !app.has("Delete default"));
    app.click("Add a new named profile");
    for wrong in ["not a name", "ci"] {
        app.type_text(wrong);
        app.click("Add");
        assert_eq!(app.profiles().len(), 4, "{wrong}");
        app.press("secondary-a");
    }
    app.type_text("Team");
    app.press("enter");
    // By name, whatever the case.
    let expected = ["default", "billing", "ci", "shop-prod", "Team"];
    assert_eq!(app.profiles(), expected);

    app.click("Rename shop-prod");
    app.press("escape");
    assert!(app.has("Add"), "only the renaming ends");
    app.click("Rename shop-prod");
    app.press("secondary-a");
    app.type_text("Team");
    app.click("Rename");
    assert_eq!(app.profiles(), expected, "it is used");
    app.press("secondary-a");
    app.type_text("shop");
    app.click("Rename");
    assert_eq!(app.profile_and_region("ReadOnly").0, "shop");
    assert_eq!(app.state("Admin"), State::Pending, "it restarts");
    app.answer(Ok(()));
    assert!(app.credentials().starts_with("[shop]\n"));
    app.press("escape");
    assert!(!app.dialog());
}

#[gpui_kit::test]
fn deleting_a_profile_asks_first(cx: &mut TestAppContext) {
    let mut app = Harness::with(cx, &SAMPLES, "[default]\nregion = theirs\n");
    app.act(|w, cx| w.double_click(("row", 1usize), cx));
    app.answer(Ok(()));
    open_profiles(&mut app);
    app.click("Delete shop-prod");
    assert!(app.has("Delete shop-prod?"));
    app.click("Cancel");
    app.closed();
    assert_eq!(app.profiles().len(), 4);

    app.click("Delete shop-prod");
    app.click("Delete");
    app.closed();
    assert_eq!(app.profiles(), ["default", "billing", "ci"]);
    assert_eq!(app.profile_and_region("ReadOnly").0, "default");
    // The active one starts again, over somebody else's `default`.
    assert!(app.has("Replace default?"));
    app.press("escape");
    app.closed();
    assert!(app.has("Delete ci"), "Options is still there");
    assert_eq!(app.state("Admin"), State::Inactive);
    app.type_text("team");
    app.press("enter");
    assert_eq!(app.profiles().len(), 4, "the focus is in the field");
}

// 012, story 1: a federated session.

const ROLE: &str = "arn:aws:iam::111122223333:role/Developer";
const PROVIDER: &str = "arn:aws:iam::111122223333:saml-provider/Example";

fn federated(alias: &str, role: &str) -> Draft {
    Draft {
        alias: alias.into(),
        profile: ProfileName::new(role.to_lowercase()).unwrap(),
        region: "eu-west-1".into(),
        access: Access::Federated {
            url: COMPANY_PAGE.into(),
            role_arn: common::role(role).role_arn,
            provider_arn: PROVIDER.into(),
        },
    }
}

impl Harness<'_> {
    fn send(&mut self, command: Command) {
        self.view.read_with(self.cx, |v, _| v.send(command));
        self.settle();
    }

    fn add_federated(&mut self, alias: &str, role: &str) {
        self.send(Command::CreateSession {
            draft: federated(alias, role),
            keys: None,
        });
    }

    /// Of the only session with this role.
    fn with_role(&mut self, role: &str) -> Session {
        self.background.read_with(self.cx, |v, _| {
            let sessions = &v.snapshot.as_ref().unwrap().sessions;
            let is = |s: &Session| paguri_core::list::Column::Role.text(s) == role;
            sessions.iter().find(|(s, _)| is(s)).unwrap().0.clone()
        })
    }

    fn start(&mut self, role: &str) {
        let session = self.with_role(role).id();
        self.send(Command::Start {
            session,
            agreement: None,
        });
        self.wait(Duration::from_secs(20));
    }

    /// The person logs in, and says so.
    fn log_in(&mut self) {
        self.company.page().logged_in = true;
        self.click("Continue");
        self.wait(Duration::from_secs(5));
        self.closed();
    }

    fn there(&mut self, id: &'static str) -> bool {
        self.act(|w, _| w.try_find(id).is_some())
    }

    /// Below profile, alias, role, address and provider.
    fn wrong(&mut self) -> [Option<String>; 5] {
        self.view.read_with(self.cx, |v, cx| {
            let (_, form) = v.session_form.as_ref().expect("the form");
            let wrong = form.read(cx).wrong(cx);
            wrong.map(|w| w.map(|w| w.to_string()))
        })
    }

    fn addresses(&mut self) -> Vec<(String, bool)> {
        self.view.read_with(self.cx, |v, _| {
            let addresses = &v.snapshot.as_ref().unwrap().addresses;
            let shown = addresses.iter();
            shown
                .map(|(a, _)| (a.url().to_owned(), a.logged_in()))
                .collect()
        })
    }
}

#[gpui_kit::test]
fn adds_a_federated_session_by_keyboard(cx: &mut TestAppContext) {
    let mut app = Harness::with(cx, &[], "");
    app.act(|w, cx| w.click("first-session", cx));
    assert!(app.has("Amazon AWS session"));
    // A new profile: the last line of the list.
    app.press("enter");
    app.type_text("nothing like it");
    app.press("down enter");
    app.type_text("example");
    app.press("tab");
    app.type_text(" Example Platform ");
    // Over the region.
    app.press("tab tab");
    app.type_text(ROLE);
    app.press("tab");
    app.type_text(COMPANY_PAGE);
    app.press("tab");
    app.type_text(PROVIDER);
    app.press("enter");
    assert!(!app.dialog());
    let session = app.with_role("Developer");
    assert_eq!(session.alias, "Example Platform");
    assert_eq!(session.profile.as_str(), "example");
    assert_eq!(app.addresses(), [(COMPANY_PAGE.into(), false)]);
    assert_eq!(app.state("Developer"), State::Inactive, "it is not started");
    assert_eq!(app.messages(), 0);
}

#[gpui_kit::test]
fn a_second_session_uses_what_is_there(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.add_federated("One", "Developer");
    app.click("Add Session");
    app.press("enter");
    app.type_text("bill");
    app.press("enter");
    app.press("tab");
    app.type_text("Two");
    app.press("tab tab");
    app.type_text(&role("Second").role_arn);
    app.press("tab enter");
    app.type_text("login.example");
    app.press("enter tab");
    app.type_text(PROVIDER);
    app.click("Create Session");
    assert!(!app.dialog());
    let (one, two) = (app.with_role("Developer"), app.with_role("Second"));
    assert_eq!(one.address(), two.address());
    assert_eq!(two.profile.as_str(), "billing");
    assert_eq!(app.addresses().len(), 1);
}

#[gpui_kit::test]
fn edits_a_federated_session(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.act(|w, cx| w.click(("row", 0usize), cx));
    assert!(!app.has("Edit Session"), "it came with a sync");
    app.add_federated("Platform", "Developer");
    let row = app.rows().iter().position(|r| r == "Platform Developer");
    app.act(|w, cx| w.click(("row", row.unwrap()), cx));
    app.act(|w, cx| w.within("action-bar").click("edit", cx));
    assert!(app.has("Edit session"));
    assert!(!app.has("Access method"));
    app.press("enter");
    assert!(app.dialog(), "it opened the list");
    app.press("escape tab secondary-a");
    app.type_text("Renamed");
    app.press("enter");
    assert!(!app.dialog());
    let session = app.with_role("Developer");
    assert_eq!(session.alias, "Renamed");
    assert_eq!(session.region, "eu-west-1");

    // Start, Change, Create Chained Session, Pin, Edit.
    app.press("shift-f10 down down down down down down down enter");
    assert!(app.dialog());
    app.press("tab enter");
    assert!(!app.dialog(), "nothing was changed");
    for leave in ["escape", "tab tab tab tab tab tab tab enter"] {
        app.act(|w, cx| w.within("action-bar").click("edit", cx));
        app.press(leave);
        assert!(!app.dialog(), "{leave}");
    }
    assert_eq!(app.messages(), 0);
}

#[gpui_kit::test]
fn the_session_form_says_what_is_wrong(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.click("Add Session");
    app.click("Create Session");
    let said = |text: &str| Some(text.to_owned());
    let expected = [
        None,
        said("A session needs an alias."),
        said("Role ARN is not valid."),
        said("The address must begin with https://."),
        said("Identity Provider is not valid."),
    ];
    assert_eq!(app.wrong(), expected);
    // The first of them has the focus.
    app.type_text("Platform");
    assert_eq!(app.wrong()[1], None, "goes when the field changes");
    app.press("tab tab");
    app.type_text(ROLE);
    app.press("tab");
    app.type_text(COMPANY_PAGE);
    app.press("tab");
    app.type_text("arn:aws:iam::444455556666:saml-provider/Exampl");
    let both = "The role is in account 111122223333. Both must be in the same account.";
    let expected = [None, None, None, None, said(both)];
    assert_eq!(app.wrong(), expected, "without a press");
    app.press("enter");
    assert_eq!(app.wrong(), expected);
    assert_eq!(app.addresses(), []);
    app.press("secondary-a");
    app.type_text(PROVIDER);
    assert_eq!(app.wrong(), [const { None }; 5]);

    // The service cannot save it.
    let workspace = app.folder.path().join("paguri");
    fs::rename(&workspace, app.folder.path().join("away")).unwrap();
    fs::write(&workspace, "").unwrap();
    app.press("enter");
    let problem = app.view.read_with(app.cx, |v, cx| {
        let (_, form) = v.session_form.as_ref().expect("it stays");
        form.read(cx).problem()
    });
    assert!(problem.is_some());
    assert_eq!(app.messages(), 0);
}

#[gpui_kit::test]
fn a_login_waits_for_continue(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.add_federated("Platform", "Developer");
    app.start("Developer");
    assert!(app.there("log-in"));
    assert_eq!(app.company.page().open, 1);
    app.click("Show the window");
    assert_eq!(app.company.page().shown, 1);

    app.press("escape");
    assert!(!app.dialog());
    assert_eq!(app.company.page().open, 0);
    assert_eq!(app.state("Developer"), State::Inactive);
    assert_eq!(app.messages(), 0, "the person knows");

    app.start("Developer");
    app.company.page().logged_in = true;
    // Continue has the focus.
    app.press("enter");
    assert!(app.there("log-in") && !app.there("show-window"));
    app.press("enter");
    app.wait(Duration::from_secs(5));
    assert!(!app.dialog());
    assert_eq!(app.state("Developer"), State::Active);
    assert!(app.credentials().starts_with("[developer]\n"));

    let id = app.with_role("Developer").id();
    app.send(Command::Stop(id));
    app.start("Developer");
    assert_eq!(app.state("Developer"), State::Active);
    assert_eq!(app.company.page().windows, 2, "no window");
    assert_eq!(app.messages(), 0);
}

#[gpui_kit::test]
fn a_login_that_did_not_finish_says_so(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.add_federated("Platform", "Developer");
    app.start("Developer");
    app.click("Continue");
    app.wait(Duration::from_secs(60));
    assert!(!app.dialog());
    assert_eq!(app.state("Developer"), State::Inactive);
    assert_eq!(app.messages(), 1);
    assert!(app.has("Close message"));
}

// 012, story 2: keep working.

#[gpui_kit::test]
fn says_that_the_company_wants_a_login(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.add_federated("Platform", "Developer");
    app.start("Developer");
    app.log_in();
    assert_eq!(app.state("Developer"), State::Active);
    app.company.page().logged_in = false;
    app.wait(Duration::from_secs(55 * 60));
    assert_eq!(app.messages(), 1);
    assert!(!app.dialog(), "no window by itself");
    let address = app.with_role("Developer").address().unwrap().number();
    let tag = format!("login-{address}");
    let notes = app.cx.shown_system_notifications();
    let note = notes.iter().find(|n| *n.tag == *tag).expect("it");
    assert_eq!(note.title, "Your company wants you to log in again");
    assert!(
        note.body.starts_with("Platform works until "),
        "{}",
        note.body
    );

    app.respond(&tag, Some("log-in"));
    app.wait(Duration::from_secs(20));
    assert!(app.there("log-in"));
    app.log_in();
    assert_eq!(app.messages(), 0, "it goes with the login");
    assert_eq!(app.state("Developer"), State::Active);
}

// 008, story 3: no network.

impl Harness<'_> {
    /// Every try for `time` ends like this.
    fn renewals_fail(&mut self, time: Duration, error: &Error) {
        for _ in 0..time.as_secs() / 5 {
            self.wait(Duration::from_secs(5));
            while let Ok((_, reply)) = self.requests.try_recv() {
                let _ = reply.send(Err(error.clone()));
            }
        }
        self.settle();
    }
}

#[gpui_kit::test]
fn says_once_that_there_is_no_network(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    for role in ["Admin", "Audit"] {
        app.start(role);
        app.answer(Ok(()));
    }
    app.wait(Duration::from_secs(50 * 60 - 60));
    let gone = paguri_aws::Error::NoNetwork.into();
    app.renewals_fail(Duration::from_secs(90), &gone);
    assert_eq!(app.messages(), 0, "seconds are not worth a message");
    app.renewals_fail(Duration::from_secs(60), &gone);
    assert_eq!(app.messages(), 1);
    app.later(Duration::from_secs(60));
    app.renewals_fail(Duration::from_secs(HOUR), &gone);
    assert_eq!(app.messages(), 1, "it stays");
    assert_eq!(app.state("Admin"), State::Active);

    app.wait(Duration::from_secs(30));
    app.answer(Ok(()));
    app.closed();
    assert_eq!(app.messages(), 0);
}

// 011: a newer Paguri.

/// A release that is signed with a key for tests.
const UPDATE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../paguri_service/tests/fixtures/updates/"
);
const WHOLE: &str = r#"[{"tag_name": "v0.2.0", "assets": [{"name": "SHA256SUMS.txt"},
    {"name": "SHA256SUMS.txt.minisig"}, {"name": "paguri-0.2.0-linux-x86_64.tar.gz"}]}]"#;
const NEWER: &str = r#"[{"tag_name": "v0.2.0"}]"#;
const RELEASE: &str = "https://github.com/shoaldev/paguri/releases/tag/v0.2.0";
const DAY: Duration = Duration::from_secs(24 * HOUR);

#[gpui_kit::test]
fn says_once_that_there_is_a_newer_version(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    assert_eq!(app.messages(), 0);
    *app.releases.lock().unwrap() = NEWER;
    app.wait(DAY);
    assert_eq!(app.messages(), 1);
    app.click("Open page");
    assert_eq!(app.cx.opened_url().as_deref(), Some(RELEASE));
    app.closed();
    app.wait(DAY);
    assert_eq!(app.messages(), 0);
}

#[gpui_kit::test]
fn the_check_for_versions_is_an_option(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.click("Options");
    assert!(!app.has("What is new"));
    app.click("Check for a new version once a day");
    *app.releases.lock().unwrap() = NEWER;
    app.wait(DAY);
    assert_eq!(app.messages(), 0, "nobody is asked");
    app.click("Check for a new version once a day");
    assert_eq!(app.messages(), 1, "asks at once");
    app.click("What is new");
    assert_eq!(app.cx.opened_url().as_deref(), Some(RELEASE));
}

// 014: updates.

#[cfg(unix)]
#[gpui_kit::test]
fn a_restart_installs_what_is_ready(cx: &mut TestAppContext) {
    let mut app = Harness::with_updates(cx, &SAMPLES, "", HOUR, true);
    let quits = Rc::new(Cell::new(0));
    let count = quits.clone();
    app.cx.update(|cx| {
        cx.on_action(move |_: &Quit, _| count.set(count.get() + 1));
    });
    *app.releases.lock().unwrap() = WHOLE;
    app.wait(DAY);
    // Waits for its keys.
    app.start("Admin");
    app.click("Restart to update");
    assert!(app.dialog(), "a session stops");
    app.click("Cancel");
    app.closed();
    assert_eq!(quits.get(), 0);

    app.click("Options");
    app.click("Restart to update");
    app.click("Restart");
    assert_eq!(quits.get(), 1);
    assert!(
        app.folder
            .path()
            .join("paguri/update/pending.json")
            .exists()
    );
}

#[gpui_kit::test]
fn the_person_decides_about_updates(cx: &mut TestAppContext) {
    let mut app = Harness::with_updates(cx, &SAMPLES, "", HOUR, true);
    app.click("Options");
    app.click("Install updates automatically");
    *app.releases.lock().unwrap() = WHOLE;
    app.wait(DAY);
    assert!(!app.has("Download"), "nobody is asked");
    app.click("Check now");
    assert_eq!(app.messages(), 0);
    app.click("Download");
    app.settle();
    assert!(app.has("Restart to update"));
    app.click("Skip this version");
    app.closed();
    assert!(!app.has("Restart to update"), "also not in the message");
    app.click("Check now");
    assert!(!app.has("Download"));
}

// 008, story 1: without the window.

impl Harness<'_> {
    fn is_open(&mut self) -> bool {
        window_of(self.cx, &self.background).is_some()
    }

    /// With the button of the window. Whether it may go at once.
    fn close(&mut self) -> bool {
        let closed = VisualTestContext::from_window(self.window, self.cx).simulate_close();
        self.settle();
        closed
    }

    fn click_tray(&mut self, click: Click) {
        self.background
            .update(self.cx, |b, cx| b.clicked(click, cx));
        self.settle();
    }

    fn toggle_in_tray(&mut self, role: &str) {
        let id = self.with_role(role).id();
        self.click_tray(Click::Toggle(id));
    }

    /// Of the menu: a check mark, the label, and brackets around what is off.
    fn tray(&mut self) -> Vec<String> {
        let shown = self
            .background
            .read_with(self.cx, |b, _| tray::shown(b.snapshot.as_ref()));
        let text = |entry: &Entry| match entry {
            Entry::Separator => "-".to_owned(),
            Entry::Item { label, enabled, .. } if !enabled => format!("({label})"),
            Entry::Item { label, checked, .. } if *checked => format!("✓ {label}"),
            Entry::Item { label, .. } => label.clone(),
        };
        shown.entries.iter().map(text).collect()
    }

    fn icon(&mut self) -> (Shape, String) {
        self.background.read_with(self.cx, |b, _| {
            let shown = tray::shown(b.snapshot.as_ref());
            (shown.shape, shown.tooltip)
        })
    }

    /// Title and text of the last notification of the system, and how many there were.
    fn notified(&mut self) -> (usize, String, String) {
        let shown = self.cx.shown_system_notifications();
        let last = shown.last();
        let text = |f: fn(&SystemNotification) -> String| last.map(f).unwrap_or_default();
        (
            shown.len(),
            text(|n| n.title.to_string()),
            text(|n| n.body.to_string()),
        )
    }
}

#[gpui_kit::test]
fn the_window_closes_and_comes_back(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.start("Admin");
    app.answer(Ok(()));
    app.click("Hide sidebar");
    app.add_user("Robot", DEVICE, "eu-west-1");
    app.start_named("Robot");
    app.settle();
    assert!(app.asks_for_code());
    let old = app.view.downgrade();
    assert!(!app.close(), "only when it is known who shows the icon");
    assert!(!app.is_open());
    assert_eq!(app.state("Admin"), State::Active);
    app.wait(Duration::from_secs(51 * 60));
    app.answer(Ok(()));
    assert_eq!(app.state("Admin"), State::Active, "renewed");
    assert!(
        !app.is_open(),
        "not for a renewal, and not twice for a code"
    );

    app.click_tray(Click::Show);
    assert!(app.is_open());
    assert_eq!(app.rows()[0], "Shop Admin");
    assert!(app.has("Show sidebar"), "as it was left");
    assert!(app.asks_for_code(), "it is still asked for");
    app.cx.run_until_parked();
    assert!(old.upgrade().is_none(), "nothing of the old window is left");
    let window = app.window;
    app.click_tray(Click::Show);
    assert_eq!(app.window, window, "no second one");
}

#[gpui_kit::test]
fn a_login_of_aws_opens_the_window_and_its_page_once(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.aws.change(|aws| aws.person = Person::Waits);
    app.close();
    app.click_tray(Click::Sync);
    assert!(app.is_open());
    assert!(app.there("log-in"));
    assert_eq!(app.cx.opened_url().as_deref(), Some(PAGE));

    app.close();
    app.wait(Duration::from_secs(10));
    assert!(!app.is_open(), "the person has closed it");
    app.cx.update(|cx| cx.open_url("https://example.com"));
    app.click_tray(Click::Show);
    assert!(app.there("log-in"));
    let page = app.cx.opened_url();
    assert_eq!(page.as_deref(), Some("https://example.com"), "not again");
    app.browser(Person::Allows);
    assert!(!app.there("log-in"));
}

#[gpui_kit::test]
fn a_page_of_a_company_opens_the_window(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.add_federated("Platform", "Operator");
    app.close();
    app.toggle_in_tray("Operator");
    app.wait(Duration::from_secs(1));
    assert!(app.is_open() && app.there("log-in"));
    // The choice of a role as well.
    app.close();
    app.company.page().logged_in = true;
    app.send(Command::ContinueLogIn);
    app.wait(Duration::from_secs(20));
    assert!(app.is_open() && app.has("Choose another role"));
}

#[gpui_kit::test]
fn a_code_and_a_question_open_the_window(cx: &mut TestAppContext) {
    let foreign = "[billing]\naws_access_key_id = AKIAEXAMPLE\n";
    let mut app = Harness::with(cx, &SAMPLES, foreign);
    app.add_user("Robot", DEVICE, "eu-west-1");
    app.close();
    app.toggle_in_tray("Audit");
    assert!(app.is_open());
    assert!(app.has("Replace billing?"));

    app.close();
    let id = app.named("Robot").0.id();
    app.click_tray(Click::Toggle(id));
    app.wait(SECOND);
    assert!(app.is_open());
    assert!(app.asks_for_code());
}

#[gpui_kit::test]
fn what_failed_without_a_window_is_said_in_the_next(cx: &mut TestAppContext) {
    let mut app = login_ends(cx);
    app.add_user("Robot", "", "eu-west-1");
    let robot = app.named("Robot").0.id();
    app.close();
    app.wait(Duration::from_secs(660));
    // Twice about one session.
    let refuses = Some(("GetSessionToken", "AccessDenied"));
    app.sts.state().refuses = refuses;
    for _ in 0..2 {
        app.click_tray(Click::Toggle(robot));
        app.wait(SECOND);
    }
    assert!(!app.is_open());
    app.click_tray(Click::Show);
    assert_eq!(app.messages(), 2, "the login that ended, and the session");

    // It works after all.
    app.close();
    for refuses in [refuses, None] {
        app.sts.state().refuses = refuses;
        app.click_tray(Click::Toggle(robot));
        app.wait(SECOND);
    }
    assert_eq!(app.named("Robot").1, State::Active);
    app.click_tray(Click::Show);
    assert_eq!(app.messages(), 0);
}

#[gpui_kit::test]
fn a_login_that_came_is_not_missed(cx: &mut TestAppContext) {
    let mut app = login_ends(cx);
    app.close();
    app.wait(Duration::from_secs(660));
    app.aws.change(|aws| aws.life = HOUR);
    let tag = format!("login-{}", app.integration_id().number());
    app.respond(&tag, Some("log-in"));
    assert!(app.is_open(), "a click opens it");
    app.browser(Person::Allows);
    app.close();
    app.click_tray(Click::Show);
    assert_eq!(app.messages(), 0);
}

#[gpui_kit::test]
fn without_a_tray_the_window_stays(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.tray.set(false);
    assert!(!app.close());
    assert!(app.is_open());
    assert_eq!(app.messages(), 1);
    let (count, title, text) = app.notified();
    assert_eq!((count, &*title), (1, "No tray on this desktop"));
    assert!(text.starts_with("Closing the window minimizes it"));
    app.click("Close message");
    app.closed();
    app.close();
    assert_eq!((app.messages(), app.notified().0), (0, 1), "once ever");
    assert!(Layout::load(&app.folder.path().join("paguri")).told_no_tray);

    // An extension that is switched on later. This time by the button that the bar draws.
    app.tray.set(true);
    app.cx.update(|cx| cx.dispatch_action(&CloseWindow));
    app.settle();
    assert!(!app.is_open());
}

#[gpui_kit::test]
fn without_a_service_closing_is_the_end(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let tray = Rc::new(Cell::new(true));
    let error = Error::AlreadyRuns;
    let background = open(cx, Err(error), folder.path().into(), tray);
    let (window, _) = window_of(cx, &background).unwrap();
    let said = cx.update_window(window, |_, w, cx| {
        w.render_frame(cx);
        let text = "Paguri runs already and does not answer. End it, then start it again.";
        !w.find_all_by_label(text).is_empty() || w.try_find("problem").is_some()
    });
    assert!(said.unwrap());
    assert!(VisualTestContext::from_window(window, cx).simulate_close());
}

#[gpui_kit::test]
fn the_end_of_the_service_and_quit_are_the_end(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    let quits = Rc::new(Cell::new(0));
    let count = quits.clone();
    app.cx.update(|cx| {
        cx.on_action(move |_: &Quit, _| count.set(count.get() + 1));
    });
    app.click_tray(Click::Quit);
    assert_eq!(quits.get(), 1);
    app.close();
    app.click_tray(Click::Quit);
    assert_eq!(quits.get(), 2, "without a window too");
    app.send(Command::ShutDown);
    assert_eq!(quits.get(), 3);
}

#[gpui_kit::test]
fn a_second_copy_shows_the_window(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.close();
    app.send(Command::Show);
    assert!(app.is_open());
}

#[gpui_kit::test]
fn the_menu_does_the_daily_work(cx: &mut TestAppContext) {
    let mut app = login_ends(cx);
    app.add_user("Robot", "", "eu-west-1");
    let rest = ["Show Paguri", "Sync", OPTIONS, "-", "Quit Paguri"];
    let expect = |app: &mut Harness, sessions: &[&str]| {
        assert_eq!(app.tray(), [sessions, &rest[..]].concat());
    };
    expect(&mut app, &["✓ Shop · ReadOnly", "-"]);
    assert_eq!(
        app.icon(),
        (Shape::Active, "Paguri: 1 session active".into())
    );

    // Open or closed, it is the same.
    for _ in 0..2 {
        app.toggle_in_tray("ReadOnly");
        expect(&mut app, &[]);
        assert_eq!(app.icon(), (Shape::Idle, "Paguri".into()));
        app.toggle_in_tray("ReadOnly");
        app.answer(Ok(()));
        expect(&mut app, &["✓ Shop · ReadOnly", "-"]);
        if app.is_open() {
            app.close();
        }
    }

    // Pinned ones, a user without a role, and one that starts.
    for (alias, new) in [("Robot", "R&D"), ("Shop", "Shop")] {
        let mut session = app.named(alias).0;
        session.pinned = true;
        session.alias = new.into();
        app.send(Command::ChangeSession(session));
    }
    expect(&mut app, &["✓ Shop · ReadOnly", "-", "R&&D", "-"]);
    let user = app.named("R&D").0.id();
    app.click_tray(Click::Toggle(user));
    expect(&mut app, &["✓ Shop · ReadOnly", "-", "R&&D", "-"]);
    app.wait(SECOND);
    expect(&mut app, &["✓ Shop · ReadOnly", "✓ R&&D", "-"]);
    assert_eq!(app.icon().1, "Paguri: 2 sessions active");

    // What the end of a login stopped stays, and a click logs in first.
    app.wait(Duration::from_secs(660));
    expect(&mut app, &["✓ R&&D", "Shop · ReadOnly", "-"]);
    let needs = (Shape::LoginEnded, "Paguri: login ended".to_owned());
    assert_eq!(app.icon(), needs, "also beside an active one");
    app.aws.change(|aws| {
        aws.life = HOUR;
        aws.person = Person::Waits;
    });
    assert!(!app.is_open());
    app.toggle_in_tray("ReadOnly");
    app.answer(Err(paguri_aws::Error::NotSignedIn.into()));
    assert!(app.is_open() && app.there("log-in"));
    app.browser(Person::Allows);
    app.answer(Ok(()));
    expect(&mut app, &["✓ Shop · ReadOnly", "✓ R&&D", "-"]);
    assert_eq!(app.icon().0, Shape::Active);
}

#[gpui_kit::test]
fn options_from_the_menu(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    for _ in 0..2 {
        app.click_tray(Click::Options);
        assert!(app.has("AWS Region"));
    }
    app.press("escape");
    assert!(!app.dialog(), "it was there once");
    app.close();
    app.click_tray(Click::Options);
    assert!(app.is_open() && app.has("AWS Region"));
}

#[gpui_kit::test]
fn an_empty_menu_has_no_groups(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let tray = Rc::new(Cell::new(true));
    let nothing = open(cx, Err(refused()), folder.path().into(), tray);
    let shown = nothing.read_with(cx, |b, _| tray::shown(b.snapshot.as_ref()));
    assert_eq!(shown.entries.len(), 5);
    let off = |e: &&Entry| matches!(e, Entry::Item { enabled: false, .. });
    let off: Vec<_> = shown.entries.iter().filter(off).collect();
    assert!(matches!(
        off[..],
        [Entry::Item {
            click: Click::Sync,
            ..
        }]
    ));
}

#[gpui_kit::test]
fn the_drawings_differ_in_shape_and_color(cx: &mut TestAppContext) {
    let drawn = [Shape::Idle, Shape::Active, Shape::LoginEnded]
        .map(|shape| cx.update(|cx| tray::pixels(shape, cx)).unwrap());
    let shape = |(_, _, pixels): &(u32, u32, Vec<u8>)| -> Vec<bool> {
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[3] > 127)
            .collect()
    };
    for (width, height, pixels) in &drawn {
        assert_eq!((*width, *height), (44, 44));
        assert_eq!(pixels.len(), 44 * 44 * 4);
    }
    // macOS shows nothing else.
    assert_ne!(shape(&drawn[0]), shape(&drawn[1]));
    assert_ne!(shape(&drawn[1]), shape(&drawn[2]));
    assert_ne!(shape(&drawn[0]), shape(&drawn[2]));

    let near = |a: &[u8], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 8);
    let has = |n: usize, color| {
        let mut pixels = drawn[n].2.as_chunks::<4>().0.iter();
        pixels.any(|p| p[3] == 255 && near(&p[..3], color))
    };
    let (blue, light) = ([0x61, 0xaf, 0xef], [0xd7, 0xda, 0xe0]);
    let (green, yellow) = ([0x98, 0xc3, 0x79], [0xe5, 0xc0, 0x7b]);
    assert!((0..3).all(|n| has(n, blue) && has(n, light)));
    assert!(has(1, green) && has(2, yellow) && !has(0, green) && !has(0, yellow));
    // At the edges as well: not darker, which is how multiplied colors look.
    for pixel in drawn[0].2.as_chunks::<4>().0.iter().filter(|p| p[3] > 16) {
        assert!(pixel[2] > 0xc0, "{pixel:?}");
    }
}

// 008, story 1: notifications.

#[gpui_kit::test]
fn what_fails_behind_the_window_is_notified(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.click_tray(Click::Show);
    app.start("Audit");
    app.answer(Err(refused()));
    app.later(Duration::from_secs(2));
    assert_eq!(app.notified().0, 0, "the window is in front");
    VisualTestContext::from_window(app.window, app.cx).deactivate_window();
    app.start("Audit");
    app.answer(Err(refused()));
    app.later(Duration::from_secs(2));
    let (count, title, text) = app.notified();
    assert_eq!((count, &*title), (1, "Billing: access denied"));
    assert!(text.starts_with("AWS refused the role"));

    // Taken back when it works.
    app.start("Audit");
    app.answer(Ok(()));
    assert!(app.cx.delivered_system_notifications().is_empty());
}

#[gpui_kit::test]
fn failures_of_one_integration_are_one_notification(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.close();
    for role in ["ReadOnly", "Audit"] {
        app.toggle_in_tray(role);
        app.answer(Err(refused()));
    }
    let user = app.named("CI User").0.id();
    app.click_tray(Click::Toggle(user));
    assert_eq!(app.notified().0, 0, "collected first");
    app.later(Duration::from_secs(2));
    let shown = app.cx.delivered_system_notifications();
    let mut shown: Vec<_> = shown
        .iter()
        .map(|n| format!("{}. {}", n.title, n.body))
        .collect();
    shown.sort();
    assert_eq!(shown.len(), 2, "{shown:?}");
    assert!(shown[0].starts_with("CI User: no access keys. "));
    assert_eq!(
        shown[1],
        "Example Corp: 2 sessions need you. Shop and Billing"
    );
    assert!(!app.is_open());

    let tag = format!("login-{}", app.integration_id().number());
    app.respond(&tag, None);
    assert!(app.is_open());
    assert_eq!(app.messages(), 3);
}

#[gpui_kit::test]
fn the_network_is_notified_and_taken_back(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.start("Admin");
    app.answer(Ok(()));
    app.close();
    app.wait(Duration::from_secs(50 * 60 - 60));
    let gone = paguri_aws::Error::NoNetwork.into();
    app.renewals_fail(Duration::from_secs(180), &gone);
    let (count, title, text) = app.notified();
    assert_eq!((count, &*title), (1, "No connection to AWS"));
    assert!(text.starts_with("Active sessions work until "));
    assert!(!app.is_open());
    app.click_tray(Click::Show);
    assert_eq!(app.messages(), 1);
    app.close();
    app.click_tray(Click::Show);
    assert_eq!(app.messages(), 1, "it is still true");
    app.wait(Duration::from_secs(30));
    app.answer(Ok(()));
    app.closed();
    assert_eq!(app.messages(), 0);
    assert!(app.cx.delivered_system_notifications().is_empty());
}

// 012, story 3: another role.

#[gpui_kit::test]
fn offers_the_roles_of_the_login(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    let roles = (0..20).map(|n| role(&format!("Role{n}"))).collect();
    app.company.page().roles = Some(roles);
    app.add_federated("Platform", "Operator");
    app.start("Operator");
    app.log_in();
    assert!(app.has("Choose another role"));
    assert_eq!(app.state("Operator"), State::Inactive);
    app.click("Cancel");
    assert!(!app.dialog());
    assert_eq!(app.messages(), 0);

    app.start("Operator");
    app.press("up down down");
    app.press("end");
    app.act(|w, _| {
        let last = w.find_by_label("Role19, 111122223333").bounds();
        let below = w.find_by_label("Use this role").bounds();
        assert!(last.bottom() < below.top(), "{last:?} {below:?}");
    });
    app.press("up enter");
    app.wait(Duration::from_secs(5));
    assert!(!app.dialog());
    assert_eq!(app.state("Role18"), State::Active, "saved and started");

    // With the mouse.
    let id = app.with_role("Role18").id();
    app.send(Command::Stop(id));
    app.company.page().roles = Some(vec![role("One"), role("Two")]);
    app.start("Role18");
    app.click("Two, 111122223333");
    app.click("Use this role");
    app.wait(Duration::from_secs(5));
    assert_eq!(app.state("Two"), State::Active);
}

// 012, story 5: the addresses.

const OTHER: &str = "https://sso.example.org/app/aws";

fn open_addresses(app: &mut Harness) {
    app.click("Options");
    app.click("IdP Url");
}

#[gpui_kit::test]
fn adds_edits_and_deletes_addresses(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.add_federated("Platform", "Developer");
    open_addresses(&mut app);
    app.click("Add a new identity provider url");
    for wrong in ["http://example.com", COMPANY_PAGE] {
        app.type_text(wrong);
        app.press("enter");
        assert_eq!(app.addresses().len(), 1, "{wrong}");
        app.press("secondary-a");
    }
    app.type_text("https://sso.example.org/app");
    app.press("enter");
    assert_eq!(app.addresses().len(), 2);
    app.click("Edit https://sso.example.org/app");
    app.press("escape");
    assert!(app.has("Add"), "only the editing ends");
    app.click("Edit https://sso.example.org/app");
    app.type_text("/aws");
    app.click("Save");
    let expected = [(COMPANY_PAGE.into(), false), (OTHER.into(), false)];
    assert_eq!(app.addresses(), expected);

    app.click(&format!("Delete {COMPANY_PAGE}"));
    assert!(app.has("This address is needed"));
    app.press("enter");
    app.closed();
    assert_eq!(app.addresses(), expected);

    // From the field: Add, Edit and Delete of the first, Edit and Delete of the second.
    app.press("tab tab tab tab tab enter");
    assert!(app.has("Delete this address?"));
    app.press("enter");
    app.closed();
    assert_eq!(app.addresses(), expected, "Cancel has the focus");
    app.press("tab tab tab tab tab enter tab enter");
    app.closed();
    assert_eq!(app.addresses(), expected[..1]);
    app.press("escape");
    assert!(!app.dialog());
}

#[gpui_kit::test]
fn logs_out_of_an_address(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.add_federated("Platform", "Developer");
    app.start("Developer");
    app.log_in();
    open_addresses(&mut app);
    let log_out = format!("Log out of {COMPANY_PAGE}");
    app.click(&log_out);
    assert!(app.has("Log out of this address?"));
    app.click("Cancel");
    app.closed();
    assert_eq!(app.state("Developer"), State::Active);

    app.click(&log_out);
    app.click("Log out");
    app.closed();
    assert_eq!(app.state("Developer"), State::Inactive);
    assert_eq!(app.addresses(), [(COMPANY_PAGE.into(), false)]);
    assert_eq!(app.company.page().forgotten, 1);
    assert!(!app.has(&log_out));

    // Nothing runs: no question.
    app.press("escape");
    app.start("Developer");
    app.log_in();
    let id = app.with_role("Developer").id();
    app.send(Command::Stop(id));
    open_addresses(&mut app);
    app.click(&log_out);
    assert!(!app.has("Log out of this address?"));
    assert_eq!(app.company.page().forgotten, 2);
}

// 007: IAM users and chained sessions.

const DEVICE: &str = "arn:aws:iam::111122223333:mfa/ada";
const KEY_ID: &str = "AKIAHIDDENEXAMPLE";
const SECRET: &str = "HIDDEN-secret";
const SECOND: Duration = Duration::from_secs(1);

impl Harness<'_> {
    fn add_user(&mut self, alias: &str, device: &str, region: &str) {
        self.send(Command::CreateSession {
            draft: Draft {
                alias: alias.into(),
                profile: ProfileName::new(alias.to_lowercase()).unwrap(),
                region: region.into(),
                access: Access::User {
                    mfa_device: device.into(),
                },
            },
            keys: Some(AccessKeys::new(KEY_ID, SECRET).unwrap()),
        });
    }

    fn add_chained(&mut self, alias: &str, assumer: &Session) {
        self.send(Command::CreateSession {
            draft: Draft {
                alias: alias.into(),
                profile: ProfileName::new(alias.to_lowercase()).unwrap(),
                region: "eu-west-1".into(),
                access: Access::Chained {
                    assumer: Assumer::of(assumer).unwrap(),
                    role_arn: format!("arn:aws:iam::444455556666:role/{alias}Role"),
                    role_session_name: String::new(),
                },
            },
            keys: None,
        });
    }

    fn named(&mut self, alias: &str) -> (Session, State) {
        self.background.read_with(self.cx, |v, _| {
            let mut sessions = v.snapshot.as_ref().unwrap().sessions.iter();
            sessions
                .find(|(s, _)| s.alias == alias)
                .expect(alias)
                .clone()
        })
    }

    fn select(&mut self, alias: &str) {
        let row = self.view.read_with(self.cx, |v, cx| {
            let rows = &v.table.read(cx).delegate().rows;
            rows.iter()
                .position(|(s, _)| s.alias == alias)
                .expect(alias)
        });
        self.act(|w, cx| w.click(("row", row), cx));
    }

    fn start_named(&mut self, alias: &str) -> SessionId {
        let session = self.named(alias).0.id();
        self.send(Command::Start {
            session,
            agreement: None,
        });
        session
    }

    /// Opens Edit from the bar.
    fn edit(&mut self, alias: &str) {
        self.closed();
        self.select(alias);
        self.act(|w, cx| w.within("action-bar").click("edit", cx));
    }

    /// `steps`: from the one that is chosen.
    fn access_method(&mut self, steps: &str) {
        self.click("Access method");
        self.press(&format!("{steps} enter"));
    }

    fn fill(&mut self, line: &str, text: &str) {
        self.click(line);
        self.press("secondary-a");
        self.type_text(text);
    }

    fn said(&mut self) -> Vec<String> {
        self.view.read_with(self.cx, |v, cx| {
            let (_, form) = v.session_form.as_ref().expect("the form");
            form.read(cx)
                .said()
                .iter()
                .map(ToString::to_string)
                .collect()
        })
    }

    fn assumer(&mut self) -> Option<Assumer> {
        self.view.read_with(self.cx, |v, cx| {
            let (_, form) = v.session_form.as_ref().expect("the form");
            form.read(cx).assumer(cx)
        })
    }

    fn focused_code(&mut self) -> bool {
        self.type_text("1");
        let typed = self.code() == "1";
        self.press("backspace");
        typed
    }

    fn code(&mut self) -> String {
        self.view.read_with(self.cx, |v, cx| {
            let (_, dialog) = v.mfa_code.as_ref().expect("the dialog");
            dialog.read(cx).typed(cx).to_string()
        })
    }

    fn asks_for_code(&mut self) -> bool {
        self.closed();
        self.there("mfa-code")
    }
}

#[gpui_kit::test]
fn the_access_method_changes_the_form(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.click("Add Session");
    app.fill("Session Alias", "Mine");
    let federated = ["SAML 2.0 Url", "Identity Provider"];
    let chained = ["Role Session Name", "Assumer Session"];
    let user = ["Mfa Device", "Access Key ID", "Secret Access Key"];
    let shows = |app: &mut Harness, method: usize| {
        for (n, lines) in [&user[..], &chained, &federated].into_iter().enumerate() {
            for line in lines {
                assert_eq!(app.has(line), n == method, "{method}: {line}");
            }
        }
        assert!(app.has("Named profile") && app.has("Region"));
    };
    shows(&mut app, 2);
    app.click("Create Session");
    assert_eq!(app.said().len(), 2);
    // By keyboard, from the alias over the profile.
    app.click("Session Alias");
    app.press("shift-tab shift-tab enter up up enter");
    shows(&mut app, 0);
    assert!(app.said().is_empty(), "what was said was about other lines");
    app.press("enter down enter");
    shows(&mut app, 1);
    app.access_method("down");
    shows(&mut app, 2);
    app.access_method("up up");
    app.fill("Access Key ID", KEY_ID);
    app.fill("Secret Access Key", SECRET);
    app.click("Create Session");
    assert!(!app.dialog());
    assert_eq!(app.named("Mine").1, State::Inactive, "the alias stayed");
}

#[gpui_kit::test]
fn adds_and_edits_an_iam_user(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.click("Add Session");
    app.access_method("up up");
    app.fill("Session Alias", "Robot");
    app.fill("Mfa Device", "no");
    app.fill("Access Key ID", "ASIAHIDDENEXAMPLE");
    app.press("enter");
    let expected = [
        "Mfa Device is not valid.",
        "This key is a temporary one. Use a key that begins with AKIA.",
        "Secret Access Key is not valid.",
    ];
    assert_eq!(app.said(), expected);
    app.press("secondary-a");
    app.type_text(DEVICE);
    assert_eq!(app.said(), expected[1..], "the first of them has the focus");
    app.press("tab secondary-a");
    app.type_text(&format!(" {KEY_ID} "));
    app.press("tab");
    app.type_text(SECRET);
    app.press("secondary-a secondary-c");
    assert!(app.cx.read_from_clipboard().is_none());
    app.press("secondary-x");
    assert!(app.cx.read_from_clipboard().is_none());

    // The keychain refuses: what was typed stays.
    let entries = app.aws.keychain.lock();
    app.press("enter");
    app.wait(SECOND);
    let problem = app.view.read_with(app.cx, |v, cx| {
        let (_, form) = v.session_form.as_ref().expect("it stays");
        form.read(cx).problem()
    });
    assert!(problem.unwrap().contains("keychain"));
    assert_eq!(app.rows().len(), 4);
    app.aws.keychain.unlock(entries);
    app.press("enter");
    assert!(!app.dialog());
    assert_eq!(app.aws.keychain.len(), 1);
    let device = Some(DEVICE.to_owned());
    assert_eq!(
        app.named("Robot").0.kind,
        SessionKind::IamUser { mfa_device: device }
    );

    app.edit("Robot");
    app.fill("Session Alias", "Robot 2");
    app.fill("Access Key ID", KEY_ID);
    app.press("enter");
    assert_eq!(app.said(), ["Secret Access Key is not valid."]);
    app.fill("Access Key ID", "");
    app.press("backspace enter");
    assert!(!app.dialog(), "the kept ones stay: {:?}", app.said());
    app.named("Robot 2");
}

#[gpui_kit::test]
fn asks_for_the_code_of_a_user(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.add_user("Robot", DEVICE, "eu-west-1");
    app.start_named("Robot");
    assert!(app.asks_for_code());
    app.type_text("a");
    app.type_text("12");
    app.press("enter");
    assert_eq!(app.code(), "12", "digits only");
    for digit in ["3", "4", "5", "6", "7"] {
        app.type_text(digit);
    }
    assert_eq!(app.code(), "123456");
    for (n, advice) in [(1, false), (2, true)] {
        app.press("enter");
        app.wait(SECOND);
        assert_eq!(app.sts.asked_for("TokenCode"), n);
        assert_eq!(app.code(), "");
        assert!(app.focused_code());
        let once = "MFA code is not valid. Wait for the next one.";
        assert_eq!(app.has(once), !advice);
        assert_eq!(
            app.has(&format!("{once} Check the Mfa Device of the session.")),
            advice
        );
        app.type_text("654321");
    }
    app.press("escape");
    assert!(!app.asks_for_code());
    assert_eq!(app.named("Robot").1, State::Inactive);

    app.start_named("Robot");
    app.sts.state().code = Some("111111");
    app.type_text("111111");
    app.click("Confirm");
    app.wait(SECOND);
    assert!(!app.asks_for_code());
    assert_eq!(app.named("Robot").1, State::Active);
    assert_eq!(app.messages(), 0);

    // Cancel by keyboard: from the field over Confirm.
    app.add_user("Other", DEVICE, "eu-west-1");
    app.start_named("Other");
    app.type_text("222222");
    app.press("tab tab enter");
    assert!(!app.asks_for_code());
    assert_eq!(app.named("Other").1, State::Inactive);
}

#[gpui_kit::test]
fn says_that_a_new_code_is_needed(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.add_user("Robot", DEVICE, "eu-west-1");
    let id = app.start_named("Robot");
    app.sts.state().code = Some("111111");
    app.type_text("111111");
    app.press("enter");
    app.wait(SECOND);
    app.wait(Duration::from_secs(11 * HOUR + 55 * 60));
    assert!(!app.asks_for_code(), "no dialog by itself");
    assert_eq!(app.messages(), 1);
    let tag = format!("login-{}", id.number());
    let notes = app.cx.shown_system_notifications();
    let note = notes.iter().find(|n| *n.tag == *tag).expect("it");
    assert_eq!(note.title, "Robot needs a new MFA code");
    assert!(note.body.starts_with("Robot works until "));

    app.respond(&tag, Some("log-in"));
    assert!(app.asks_for_code());
    app.press("escape");
    assert_eq!(app.messages(), 1, "it is still true");
    assert_eq!(app.named("Robot").1, State::Active);
    app.click("Enter code");
    assert!(app.asks_for_code());
    app.sts.state().code = Some("222222");
    app.type_text("222222");
    app.press("enter");
    app.wait(SECOND);
    app.closed();
    assert_eq!(app.messages(), 0);
    app.wait(Duration::from_secs(HOUR));
    assert_eq!(app.named("Robot").1, State::Active);
}

#[gpui_kit::test]
fn creates_a_chained_session_from_the_menu(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.select("Billing");
    // Start, Change, Open Web Console, Create Chained Session.
    app.press("shift-f10 down down down down enter");
    assert!(app.dialog() && app.has("Assumer Session"));
    let billing = app.with_role("Audit");
    assert_eq!(app.assumer(), Assumer::of(&billing));
    app.fill("Session Alias", "Partner");
    app.fill("Role ARN", "no");
    app.fill("Role Session Name", "x");
    app.press("enter");
    let expected = [
        "Role ARN is not valid.",
        "Use 2 to 64 letters, digits and _ + = , . @ -.",
    ];
    assert_eq!(app.said(), expected);
    app.fill("Role ARN", "arn:aws:iam::444455556666:role/Deploy");
    app.fill("Role Session Name", "ada");
    // Another one, found by typing.
    app.press("tab enter");
    app.type_text("admin");
    app.press("enter");
    let admin = app.with_role("Admin");
    assert_eq!(app.assumer(), Assumer::of(&admin));
    app.click("Create Session");
    assert!(!app.dialog());
    let kind = SessionKind::IamRoleChained {
        assumer: Assumer::of(&admin).unwrap(),
        role_arn: "arn:aws:iam::444455556666:role/Deploy".into(),
        role_session_name: Some("ada".into()),
    };
    assert_eq!(app.named("Partner").0.kind, kind);

    // With the mouse, and not for a chained one.
    app.act(|w, cx| w.right_click(("row", 0usize), cx));
    app.click("Create Chained Session");
    assert!(app.dialog());
    app.press("escape");
    app.closed();
    app.select("Partner");
    app.press("shift-f10");
    assert!(app.has("Pin Session") && !app.has("Create Chained Session"));
    app.press("escape");

    app.edit("Partner");
    assert_eq!(app.assumer(), Assumer::of(&admin));
    app.press("tab enter");
    assert!(!app.dialog(), "saved");

    // Its assumer is away until the next login.
    let integration = app.integration_id();
    app.send(Command::LogOut(integration));
    app.edit("Partner");
    assert_eq!(app.assumer(), None);
    app.press("tab enter");
    assert_eq!(app.said(), ["Choose the session it starts from."]);
}

#[gpui_kit::test]
fn an_assumer_can_be_told_from_another(cx: &mut TestAppContext) {
    let mut app = Harness::with(cx, &[], "");
    app.act(|w, cx| w.click("first-session", cx));
    app.access_method("up");
    app.click("Create Session");
    let choose = "Choose the session it starts from.";
    assert_eq!(app.said().last().unwrap(), choose, "there is none");
    app.press("escape");
    app.closed();

    app.add_user("Robot", "", "eu-west-1");
    for n in 0..300 {
        app.view.read_with(app.cx, |v, _| {
            let mut draft = federated(&format!("Platform {n}"), "Developer");
            draft.region = "us-east-1".into();
            v.send(Command::CreateSession { draft, keys: None });
        });
    }
    app.add_user("Robot", "", "us-west-2");
    let robots: Vec<_> = app.view.read_with(app.cx, |v, _| {
        let sessions = &v.snapshot.as_ref().unwrap().sessions;
        let robots = sessions.iter().filter(|(s, _)| s.alias == "Robot");
        robots.map(|(s, _)| Assumer::of(s)).collect()
    });
    let first = app.named("Platform 0").0;
    app.add_chained("Chained", &first);
    app.click("Add Session");
    app.access_method("up");
    for (search, expected) in [
        ("robot · us-w", robots[1].clone()),
        ("robot", robots[0].clone()),
        ("platform 299", Assumer::of(&app.named("Platform 299").0)),
    ] {
        app.click("Assumer Session");
        app.type_text(search);
        app.press("down up enter");
        assert_eq!(app.assumer(), expected, "{search}");
    }
    app.click("Assumer Session");
    app.type_text("chainedrole");
    app.press("enter");
    let last = Assumer::of(&app.named("Platform 299").0);
    assert_eq!(app.assumer(), last, "a chained one is not offered");
}

#[gpui_kit::test]
fn tests_the_credentials(cx: &mut TestAppContext) {
    let passed = "Test passed. Credentials can be generated. None were saved.";
    let mut app = Harness::new(cx);
    app.add_user("Robot", DEVICE, "eu-west-1");
    app.add_user("Plain", "", "eu-west-1");
    let (robot, plain) = (app.named("Robot").0, app.named("Plain").0);
    app.add_chained("Billed", &plain);
    app.add_chained("Night", &robot);
    app.add_federated("Platform", "Developer");
    app.click("Add Session");
    assert!(!app.has("Test credentials"));
    app.press("escape");

    for (alias, said) in [
        ("Plain", passed),
        ("Billed", passed),
        (
            "Robot",
            "Test passed. The access keys work. The MFA code is asked for when the session starts.",
        ),
        ("Night", "MFA code needed. Start Robot, then test again."),
        ("Platform", "Log in first. Start Platform, then test again."),
    ] {
        app.edit(alias);
        app.click("Test credentials");
        app.wait(Duration::from_secs(2));
        assert!(app.has(said), "{alias}");
        assert!(!app.asks_for_code());
        app.click("Session Alias");
        app.type_text("x");
        assert!(!app.has(said), "{alias}: something was typed");
        app.press("escape");
    }
    assert_eq!(app.company.page().windows, 0);
    assert_eq!(app.credentials(), "");

    app.sts.state().refuses = Some(("AssumeRole", "AccessDenied"));
    app.edit("Billed");
    app.fill("Role ARN", "no");
    app.click("Test credentials");
    assert_eq!(app.said(), ["Role ARN is not valid."]);
    app.fill("Role ARN", ROLE);
    // By keyboard: name, assumer, Edit Session, Cancel, Test credentials.
    app.press("tab tab tab tab tab enter");
    app.wait(Duration::from_secs(2));
    app.act(|w, _| {
        let said = w.find("test-result").bounds();
        assert!(said.bottom() < w.find_by_label("Test credentials").bounds().top());
    });
    assert!(app.has(
        "Access denied. Plain may not assume this role. Its trust policy must allow it. A role \
         that asks for an MFA code can only start from an IAM User with an MFA device."
    ));

    // The form closes while it runs.
    app.click("Test credentials");
    app.click("Cancel");
    app.wait(Duration::from_secs(2));
    assert!(!app.dialog());
    assert_eq!(app.messages(), 0);
}

#[gpui_kit::test]
fn a_refused_chain_names_its_assumer(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.add_user("Plain", "", "eu-west-1");
    let plain = app.named("Plain").0;
    app.add_chained("Billed", &plain);
    app.sts.state().refuses = Some(("GetSessionToken", "InvalidClientTokenId"));
    app.start_named("Billed");
    app.wait(SECOND);
    assert_eq!(app.messages(), 1);
    assert_eq!(app.named("Billed").1, State::Inactive);

    // One that is away is named by its role.
    let gone = Assumer::Role {
        integration: app.integration_id(),
        account_id: "444455556666".into(),
        role: "Gone".into(),
    };
    let name = app.view.read_with(app.cx, |v, _| v.starts_from(&gone).name);
    assert_eq!(name, "Gone in 444455556666");
}

#[gpui_kit::test]
fn deleting_an_assumer_names_what_goes_too(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    let (audit, admin) = (app.with_role("Audit"), app.with_role("Admin"));
    app.add_chained("One", &audit);
    app.add_user("Robot", "", "eu-west-1");
    let robot = app.named("Robot").0;
    for n in 0..30 {
        app.add_chained(&format!("Of{n}"), &robot);
    }
    app.add_chained("Two", &admin);
    app.select("Robot");
    app.act(|w, cx| w.within("action-bar").click("delete", cx));
    app.act(|w, _| {
        let list = w.find("going-too").bounds();
        assert!(list.size.height <= gpui_kit::px(160.), "it scrolls");
    });
    app.click("Delete");
    app.closed();
    assert_eq!(app.rows().len(), 6);
    assert_eq!(app.aws.keychain.len(), 0);

    app.select("One");
    app.act(|w, cx| w.within("action-bar").click("delete", cx));
    assert!(!app.there("going-too"));
    app.press("escape");
    app.closed();
    app.integration_menu("logged out");
    app.click("Delete");
    assert!(app.there("going-too"));
    app.click("Delete");
    app.closed();
    assert_eq!(app.rows(), ["CI User "]);
}

// 010: the web console, copy, filters, segments and columns.

const CONSOLE: &str = "https://signin.aws.amazon.com/federation?Action=login&Issuer=Paguri&";

impl Harness<'_> {
    fn copied(&mut self) -> Option<String> {
        self.cx.read_from_clipboard().and_then(|item| item.text())
    }

    /// Forgets the page that was opened last.
    fn opened(&mut self) -> bool {
        let opened = self.cx.opened_url().is_some_and(|u| u.starts_with(CONSOLE));
        self.cx.update(|cx| cx.open_url("https://example.com"));
        opened
    }

    /// In the menu that is open: what it says is often also in the table.
    fn item(&mut self, label: &str) {
        self.act(|w, cx| {
            let menu = w.within("popup-menu");
            let at = menu.find_by_label(label).bounds().center();
            w.pointer_move(at, None, cx);
            w.pointer_down(at, MouseButton::Left, cx);
            w.pointer_up(at, MouseButton::Left, cx);
        });
    }

    fn row_menu(&mut self, alias: &str) {
        self.select(alias);
        self.press("shift-f10");
    }

    /// One click in the menu of a filter.
    fn choose(&mut self, filter: &str, line: &str) {
        self.click(&format!("Filter by {filter}"));
        self.item(line);
    }

    fn save_segment(&mut self, name: &str) {
        self.click("Segment name");
        self.type_text(name);
        self.press("enter");
    }

    /// The names in the sidebar, and which of them is marked.
    fn segments(&mut self) -> (Vec<String>, Option<String>) {
        self.view.read_with(self.cx, |v, _| {
            let marked = v.segments().iter().find(|s| v.is_shown(s));
            let marked = marked.map(|s| s.name.clone());
            let names = v.segments().iter().map(|s| s.name.clone());
            (names.collect(), marked)
        })
    }

    /// Those of the table.
    fn columns(&mut self) -> Vec<&'static str> {
        self.view.read_with(self.cx, |v, cx| {
            let columns = &v.table.read(cx).delegate().columns;
            columns.iter().map(|c| c.name()).collect()
        })
    }
}

#[gpui_kit::test]
fn opens_the_web_console(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.add_user("Plain", "", "eu-west-1");
    let plain = app.named("Plain").0;
    app.add_chained("Billed", &plain);
    // From the menu, from the bar, and with Ctrl or Command and a click.
    app.row_menu("Billed");
    app.item("Open Web Console");
    app.wait(5 * SECOND);
    assert!(app.opened());
    app.act(|w, cx| w.within("action-bar").click("web-console", cx));
    app.wait(5 * SECOND);
    assert!(app.opened());
    let row = app.rows().iter().position(|r| r.starts_with("Billed"));
    let row = row.unwrap();
    let secondary = app.cx.update(|cx| Modifiers::secondary_key(cx));
    for id in ["row", "start"] {
        app.act(|w, cx| w.click_with_modifiers((id, row), secondary, cx));
        app.wait(5 * SECOND);
        assert!(app.opened(), "{id}");
    }
    let twice = ClickOptions::new().with_count(2).with_modifiers(secondary);
    app.act(|w, cx| w.click_with_options(("row", row), twice, cx));
    app.wait(5 * SECOND);
    assert!(app.opened());
    assert_eq!(app.named("Billed").1, State::Inactive);
    assert_eq!(
        app.sts.asked_for("getSigninToken"),
        5,
        "a double-click counts once"
    );
    assert_eq!((app.messages(), app.copied()), (0, None));

    app.select("Plain");
    assert!(!app.has("Open Web Console"), "not in the bar");
    app.press("shift-f10");
    assert!(app.has("Pin Session") && !app.has("Open Web Console"));
    app.press("escape");

    app.sts.state().console = false;
    app.row_menu("Billed");
    app.item("Open Web Console");
    app.wait(5 * SECOND);
    assert!(!app.opened());
    assert_eq!(app.messages(), 1);
}

#[gpui_kit::test]
fn opens_the_web_console_without_a_window(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.add_user("Plain", "", "eu-west-1");
    let plain = app.named("Plain").0;
    app.add_chained("Billed", &plain);
    app.row_menu("Billed");
    app.item("Open Web Console");
    assert!(!app.close());
    app.wait(5 * SECOND);
    assert!(app.opened());
}

#[gpui_kit::test]
fn copies_what_a_session_has(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.add_user("Plain", "", "eu-west-1");
    let plain = app.named("Plain").0;
    app.add_chained("Billed", &plain);
    app.add_federated("Platform", "Developer");
    let all = [
        "Account Number",
        "Role Arn",
        "Profile name",
        "Web Console Url",
    ];
    let billed = [
        "444455556666",
        "arn:aws:iam::444455556666:role/BilledRole",
        "billed",
    ];
    let platform = ["111122223333", ROLE, "developer"];
    for (alias, texts) in [
        ("Billing", [Some("111122223333"), None, Some("billing")]),
        ("Billed", billed.map(Some)),
        ("Platform", platform.map(Some)),
        ("Plain", [None, None, Some("plain")]),
    ] {
        for (name, text) in all.into_iter().zip(texts) {
            app.row_menu(alias);
            app.click("Copy");
            assert_eq!(app.has(name), text.is_some(), "{alias}: {name}");
            assert_eq!(app.has("Web Console Url"), alias != "Plain", "{alias}");
            if text.is_some() {
                app.click(name);
                assert_eq!(app.copied().as_deref(), text, "{alias}: {name}");
            } else {
                app.press("escape escape");
            }
        }
    }
    assert_eq!(app.messages(), 0);

    // By keyboard, the last of them.
    app.row_menu("Billed");
    app.press("down down down down right up enter");
    app.wait(5 * SECOND);
    assert!(app.copied().unwrap().starts_with(CONSOLE));
    assert!(!app.opened());
    assert_eq!(app.messages(), 1);
    assert!(app.table_has_focus());
}

#[gpui_kit::test]
fn filters_leave_what_fits(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    assert!(!app.has("Filter by Provider"));
    app.press("secondary-f shift-tab enter");
    app.choose("Provider", "AWS Single Sign-On");
    assert_eq!(app.rows(), ["Shop ReadOnly", "Shop Admin", "Billing Audit"]);
    app.choose("Region", "us-east-1");
    assert_eq!(app.rows(), ["Billing Audit"]);
    app.choose("Region · 1", "ap-southeast-1");
    assert_eq!(app.rows().len(), 3, "one of them is enough");
    app.choose("Profile", "billing");
    app.click("Filter by Integration");
    app.act(|w, cx| w.press("down", cx));
    app.press("enter");
    assert_eq!(app.rows(), ["Billing Audit"]);
    app.press("secondary-f");
    app.type_text("shop");
    assert!(app.has("No sessions match “shop” and the filters"));
    app.click("Clear search");
    assert_eq!(app.rows(), ["Billing Audit"]);
    app.choose("Region · 2", "us-east-1");
    assert!(app.has("No sessions match the filters"));
    app.click("Reset filters");
    assert_eq!(app.rows().len(), 4);

    // Hidden, the filters go on.
    app.choose("Profile", "ci");
    app.click("Filter");
    assert!(!app.has("Filter by Provider"));
    assert_eq!(app.rows(), ["CI User "]);
    app.click("Filter");
    app.press("secondary-f");
    app.type_text("ci");
    app.click("Reset");
    assert_eq!(app.rows(), ["CI User "], "the search stays");
}

#[gpui_kit::test]
fn a_filter_shows_what_is_gone(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.click("Filter");
    let integration = app.integration_id();
    app.choose("Integration", "Example Corp");
    app.send(Command::DeleteIntegration(integration));
    assert!(app.rows().is_empty());
    app.choose("Integration · 1", "Removed integration");
    assert_eq!(app.rows(), ["CI User "]);
    app.click("Filter by Integration");
    assert!(app.has("Nothing to choose from"));
}

#[gpui_kit::test]
fn segments_are_kept_and_applied(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.click("Filter");
    app.save_segment("Nothing");
    assert!(app.segments().0.is_empty(), "without a filter");
    app.press("secondary-a backspace");
    app.choose("Region", "us-west-2");
    app.click("Save segment");
    assert!(app.segments().0.is_empty(), "without a name");
    app.click("Pinned");
    app.save_segment(" West ");
    let west = || Some("West".to_owned());
    assert_eq!(app.segments(), (vec!["West".into()], west()));
    assert_eq!(
        app.rows(),
        ["CI User "],
        "all sessions, not only pinned ones"
    );

    app.click("Pinned");
    assert_eq!(app.rows(), ["Billing Audit"], "its filter does not stay");
    assert_eq!(app.segments().1, None);
    app.click("West");
    assert_eq!(
        (app.rows(), app.segments().1),
        (vec!["CI User ".into()], west())
    );
    app.act(|w, _| {
        let marked = |label| w.find_by_label(label).selected();
        assert_eq!(
            (marked("West"), marked("All Sessions")),
            (Some(true), Some(false))
        );
    });
    app.choose("Region · 1", "us-east-1");
    assert_eq!(app.segments().1, None, "the filters are others");
    app.click("Segment name");
    app.type_text("Both");
    app.click("Save segment");
    assert_eq!(app.segments().1.as_deref(), Some("Both"));

    app.click("All Sessions");
    assert_eq!(app.rows().len(), 4);
    app.click("Hide segments");
    assert!(!app.has("West"));
    app.later(Duration::from_millis(600));
    assert!(!Layout::load(&app.folder.path().join("paguri")).segments);
    app.click("Show segments");

    // The marked one takes its filter along; another one does not.
    app.click("West");
    let both = app.act(|w, _| w.find_by_label("Both").bounds().center());
    app.act(|w, cx| {
        w.pointer_move(both, None, cx);
        w.pointer_down(both, MouseButton::Right, cx);
        w.pointer_up(both, MouseButton::Right, cx);
    });
    app.click("Delete");
    assert_eq!(app.segments(), (vec!["West".into()], west()));
    app.click("West");
    app.press("shift-f10 down enter");
    assert_eq!(app.segments(), (Vec::new(), None));
    assert_eq!(app.rows().len(), 4);
}

#[gpui_kit::test]
fn columns_can_be_hidden(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    let all = ["Session", "Role", "Provider", "Named Profile", "Region"];
    assert_eq!(app.columns(), all);
    app.click("Columns");
    let session = |w: &mut Window, _: &mut App| {
        let menu = w.within("popup-menu");
        menu.try_find_by_label("Session").is_some()
    };
    assert!(!app.act(session), "it is always shown");
    app.item("Role");
    app.click("Columns");
    app.item("Provider");
    assert_eq!(app.columns(), ["Session", "Named Profile", "Region"]);
    assert!(!app.has("Sort by Role") && app.has("Sort by Region"));
    // What is not shown does not move the others.
    app.click("Sort by Region");
    assert_eq!(app.rows()[3], "CI User ");
    app.press("secondary-f");
    app.type_text("audit");
    assert_eq!(app.rows(), ["Billing Audit"], "still found by its role");

    app.later(Duration::from_millis(600));
    let layout = Layout::load(&app.folder.path().join("paguri"));
    assert!(!layout.shows(paguri_core::list::Column::Role));
    app.click("Columns");
    app.item("Role");
    assert_eq!(
        app.columns(),
        ["Session", "Role", "Named Profile", "Region"]
    );
}

#[gpui_kit::test]
fn the_length_of_a_console_applies_at_once(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.click("Options");
    app.click("Session duration");
    app.press("down down enter");
    let hours = app
        .view
        .read_with(app.cx, |v, _| v.snapshot.as_ref().unwrap().console_hours);
    assert_eq!(hours, 3);
    assert!(app.has("Done"), "stays open");
}
