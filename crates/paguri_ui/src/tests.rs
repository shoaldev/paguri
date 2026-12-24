//! The user stories of 004 in a window without a display, with a real service, an AWS that the
//! test answers for, and everything on disk in a temporary folder.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gpui_kit::component::{Root, WindowExt as _};
use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, Entity, Focusable as _, TestAppContext, Window,
};
use paguri_core::aws_files::Paths;
use paguri_core::keys::Keys;
use paguri_core::layout::Layout;
use paguri_core::profile::ProfileName;
use paguri_core::session::{Session, SessionKind, State};
use paguri_core::workspace::Store;
use paguri_service::{Commands, Config, Error, prepare};
use tokio::sync::{mpsc, oneshot};

use crate::theme;
use crate::window::{MainWindow, bind_keys};

type Reply = oneshot::Sender<Result<Keys, Error>>;

/// Alias, role, profile, region, pinned. No role: an IAM user.
type Sample = (&'static str, &'static str, &'static str, &'static str, bool);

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
    requests: mpsc::UnboundedReceiver<(Session, Reply)>,
    /// The service runs here, only while the test lets it.
    runtime: tokio::runtime::Runtime,
    folder: tempfile::TempDir,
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
                "" => SessionKind::IamUser,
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
        let folder = tempfile::tempdir().unwrap();
        workspace(&folder.path().join("paguri"), samples);
        fs::create_dir(folder.path().join(".aws")).unwrap();
        fs::write(folder.path().join(".aws/credentials"), credentials).unwrap();
        let (asked, requests) = mpsc::unbounded_channel();
        let config = Config {
            folder: folder.path().join("paguri"),
            paths: Paths::new(None, None, folder.path()),
            source: Arc::new(move |_, session| {
                let (reply, answer) = oneshot::channel();
                asked.send((session, reply)).unwrap();
                Box::pin(async move { answer.await.unwrap_or(Err(refused())) })
            }),
            now: Arc::new(SystemTime::now),
        };
        let (commands, runner) = prepare(config).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        runtime.spawn(runner.run());
        let data = folder.path().join("paguri");
        let (window, view) = open(cx, Ok(commands), data);
        let mut harness = Self {
            cx,
            window,
            view,
            requests,
            runtime,
            folder,
        };
        harness.settle();
        harness
    }

    /// Lets window and service answer each other until nothing is left to do.
    fn settle(&mut self) {
        for _ in 0..3 {
            self.cx.run_until_parked();
            self.runtime.block_on(async {
                for _ in 0..20 {
                    tokio::task::yield_now().await;
                }
            });
        }
        self.cx.run_until_parked();
        draw(self.cx, self.window);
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
            let path = w.find_by_label(label).path().to_vec();
            let (id, scope) = path.split_last().unwrap();
            match scope.last() {
                Some(scope) => w.within(scope.clone()).click(id.clone(), cx),
                None => w.click(id.clone(), cx),
            }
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
        self.view.read_with(self.cx, |v, _| {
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

    fn table_has_focus(&mut self) -> bool {
        let view = self.view.clone();
        self.act(move |w, cx| view.read(cx).table.focus_handle(cx).is_focused(w))
    }

    fn messages(&mut self) -> usize {
        self.act(|w, cx| w.notifications(cx).len())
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
) -> (AnyWindowHandle, Entity<MainWindow>) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::install(cx);
        bind_keys(cx);
        // Animations follow the clock of the computer, not that of the test.
        cx.set_reduce_motion(true);
    });
    let mut view = None;
    let window = cx.add_window(|window, cx| {
        let made = cx.new(|cx| MainWindow::new(commands, folder, window, cx));
        view = Some(made.clone());
        Root::new(made, window, cx)
    });
    (window.into(), view.unwrap())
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

    // What a later spec makes work does nothing.
    app.act(|w, cx| w.within("action-bar").click("change-region", cx));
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
        app.press("down down enter");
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
    let (window, _) = open(cx, Err(error.into()), folder.path().into());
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

    // The second entry of the menu pins.
    for key in ["shift-f10", "menu"] {
        app.press(&format!("{key} down down enter"));
        assert!(app.table_has_focus());
    }
    let pinned = |app: &mut Harness| app.act(|w, _| w.find_all_by_label("Unpin Session").len());
    assert_eq!(pinned(&mut app), 0, "pinned and unpinned");

    // `Enter` on the question is Cancel until Tab went to Delete.
    app.press("shift-f10 down down down enter");
    assert!(app.has("Delete Shop?"));
    app.press("enter");
    app.later(Duration::from_secs(1));
    assert_eq!(app.rows().len(), 2);
    assert!(app.table_has_focus());
    app.press("shift-f10 down down down enter tab enter");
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
    // Sidebar button, search, two sections, five column names, table, start, pin, delete.
    assert_eq!(stops.len(), 13);
}

#[gpui_kit::test]
fn a_column_name_and_a_section_by_keyboard(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.press("secondary-f tab");
    app.press("tab enter");
    assert_eq!(app.rows(), ["Billing Audit"], "Pinned");
    app.press("shift-tab space");
    assert_eq!(app.rows().len(), 4);
    app.press("tab tab tab enter");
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
    app.press("secondary-f shift-tab shift-tab enter");
    app.later(Duration::from_secs(1));
    assert_eq!(app.messages(), 0);
}

#[gpui_kit::test]
fn a_warning_leaves(cx: &mut TestAppContext) {
    let mut app = Harness::new(cx);
    app.act(|w, cx| w.double_click(("row", 0usize), cx));
    app.answer(Err(paguri_aws::Error::NotSignedIn.into()));
    assert_eq!(app.messages(), 1);
    app.later(Duration::from_secs(6));
    app.later(Duration::from_secs(1));
    assert_eq!(app.messages(), 0);
}

#[gpui_kit::test]
fn a_profile_of_somebody_else_is_left_alone(cx: &mut TestAppContext) {
    let theirs = "[billing]\naws_access_key_id = theirs\n";
    let mut app = Harness::with(cx, &SAMPLES, theirs);
    app.act(|w, cx| w.double_click(("row", 2usize), cx));
    assert!(app.requests.is_empty(), "asks before it gets keys");
    assert_eq!(app.messages(), 1);
    assert_eq!(app.state("Audit"), State::Inactive);
    let credentials = fs::read_to_string(app.folder.path().join(".aws/credentials"));
    assert_eq!(credentials.unwrap(), theirs);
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

    let (window, _) = open(app.cx, Err(refused()), folder);
    draw(app.cx, window);
    let checked = app.cx.update_window(window, |_, w, _| {
        assert!(w.try_find("sidebar-lines").is_none());
        assert!(w.try_find_by_label("Show sidebar").is_some());
    });
    checked.unwrap();
}
