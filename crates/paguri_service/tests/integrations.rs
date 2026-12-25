//! The user stories of 005, with a stand-in for AWS, a keychain in memory and a clock that is moved.

mod common;

use std::fs;
use std::sync::Arc;
use std::time::Duration;

use paguri_core::aws_files::Paths;
use paguri_core::integration::IntegrationId;
use paguri_core::keys::Keys;
use paguri_core::session::{Session, SessionId, State};
use paguri_service::{
    About, Command, Commands, Config, Error, Event, Kind, Link, Snapshot, Source, Step, prepare,
};
use tokio::sync::{mpsc, oneshot};

use common::{ACCOUNT, Aws, HOUR, Person, REFRESH, ROLE};
use paguri_service::sso::Sso;

const MINUTE: Duration = Duration::from_secs(60);
const DATA: &str = "444455556666";
const LOGIN: &str = "/device_authorization";

struct App {
    aws: Aws,
    folder: tempfile::TempDir,
    paths: Paths,
    commands: Commands,
    events: mpsc::UnboundedReceiver<Event>,
    runner: tokio::task::JoinHandle<()>,
    /// Everything that was said, as a log could show it.
    said: String,
    now: Option<Snapshot>,
}

impl App {
    fn new(aws: Aws) -> Self {
        Self::open(aws, tempfile::tempdir().unwrap())
    }

    fn open(aws: Aws, folder: tempfile::TempDir) -> Self {
        let sso = aws.sso();
        let source = sso.source();
        Self::with(aws, folder, sso, source)
    }

    /// `source` answers the sessions.
    fn with(aws: Aws, folder: tempfile::TempDir, sso: Sso, source: Source) -> Self {
        let paths = Paths::new(None, None, folder.path());
        let clock = aws.clock.clone();
        let config = Config {
            folder: folder.path().join("paguri"),
            paths: paths.clone(),
            program: std::env::current_exe().unwrap(),
            source,
            sso,
            saml: common::saml(),
            iam: common::iam(),
            updates: None,
            now: Arc::new(move || clock.now()),
        };
        let (commands, runner) = prepare(config).unwrap();
        Self {
            aws,
            folder,
            paths,
            events: commands.listen(),
            commands,
            runner: tokio::spawn(runner.run()),
            said: String::new(),
            now: None,
        }
    }

    async fn restart(self) -> Self {
        self.send(Command::ShutDown);
        self.runner.await.unwrap();
        Self::open(self.aws, self.folder)
    }

    /// With one integration that was synced.
    async fn synced(aws: Aws) -> Self {
        let mut app = Self::new(aws);
        app.add();
        app.idle(1).await;
        app
    }

    fn send(&self, command: Command) {
        self.commands.send(command);
    }

    fn add(&self) {
        self.send(Command::AddIntegration {
            alias: "Example Corp".into(),
            start_url: "https://example.awsapps.com/start/#/".into(),
            region: "eu-west-1".into(),
        });
    }

    fn start(&self, session: SessionId) {
        self.send(Command::Start {
            session,
            agreement: None,
        });
    }

    async fn event(&mut self) -> Event {
        let event = tokio::time::timeout(48 * 60 * MINUTE, self.events.recv()).await;
        let event = event.expect("an event").expect("a service");
        self.said += &format!("{event:?}\n");
        if let Event::Changed(snapshot) = &event {
            self.now = Some(snapshot.clone());
        }
        event
    }

    /// Until the wanted state; every other event on the way is a failure of the test.
    async fn until(&mut self, wanted: impl Fn(&Snapshot) -> bool) -> Snapshot {
        loop {
            match self.event().await {
                Event::Changed(snapshot) if wanted(&snapshot) => return snapshot,
                Event::Changed(_) => {}
                other => panic!("{other:?}"),
            }
        }
    }

    /// So many integrations, and nothing goes on.
    async fn idle(&mut self, integrations: usize) -> Snapshot {
        self.until(|s| {
            s.integrations.len() == integrations
                && s.login.is_none()
                && s.integrations.iter().all(|(_, link)| *link != Link::Busy)
        })
        .await
    }

    async fn state(&mut self, session: SessionId, state: State) {
        self.until(|s| s.sessions.contains_state(session, state))
            .await;
    }

    /// The next event that is not a change of the state.
    async fn told(&mut self) -> Event {
        loop {
            match self.event().await {
                Event::Changed(_) => {}
                other => return other,
            }
        }
    }

    async fn failure(&mut self) -> (About, Kind) {
        match self.told().await {
            Event::Failed { about, error } => (about, error.kind()),
            other => panic!("{other:?}"),
        }
    }

    /// What was sent until now, and the state after it.
    async fn quiet(&mut self, time: Duration) -> Vec<Event> {
        let end = tokio::time::Instant::now() + time;
        let mut told = Vec::new();
        while let Ok(event) = tokio::time::timeout_at(end, self.events.recv()).await {
            match event.unwrap() {
                Event::Changed(snapshot) => self.now = Some(snapshot),
                other => told.push(other),
            }
        }
        told
    }

    fn snapshot(&self) -> &Snapshot {
        self.now.as_ref().unwrap()
    }

    fn id(&self) -> IntegrationId {
        self.snapshot().integrations[0].0.id()
    }

    fn link(&self) -> Link {
        self.snapshot().integrations[0].1
    }

    fn session(&self, index: usize) -> &Session {
        &self.snapshot().sessions[index].0
    }

    fn sessions(&self) -> Vec<String> {
        let sessions = self.snapshot().sessions.iter();
        let role = |s| paguri_core::list::Column::Role.text(s);
        sessions
            .map(|(s, _)| format!("{} {}", s.alias, role(s)))
            .collect()
    }

    fn credentials(&self) -> String {
        fs::read_to_string(&self.paths.credentials).unwrap_or_default()
    }
}

trait ContainsState {
    fn contains_state(&self, session: SessionId, state: State) -> bool;
}

impl ContainsState for Vec<(Session, State)> {
    fn contains_state(&self, session: SessionId, state: State) -> bool {
        self.iter()
            .any(|(s, now)| s.id() == session && *now == state)
    }
}

fn many(aws: &Aws) {
    aws.change(|a| {
        a.roles = vec![
            ("Data", DATA, "Admin"),
            ("Shop", ACCOUNT, "Admin"),
            ("Shop", ACCOUNT, ROLE),
        ];
    });
}

// Story 1: from nothing to a working tool.

#[tokio::test(start_paused = true)]
async fn from_the_form_to_the_credentials_file() {
    let aws = Aws::new(8 * HOUR, false);
    many(&aws);
    let mut app = App::new(aws);
    app.add();
    let waiting = app.until(|s| s.login.as_ref().is_some_and(|l| l.code.is_some()));
    let waiting = waiting.await;
    let login = waiting.login.unwrap();
    assert_eq!(login.code.unwrap().code, "KQWX-PLMD");
    assert_eq!(login.integration, Some(waiting.integrations[0].0.id()));
    assert_eq!(waiting.integrations[0].1, Link::Busy);

    app.idle(1).await;
    assert_eq!(app.link(), Link::LoggedIn);
    assert_eq!(
        app.sessions(),
        ["Data Admin", "Shop Admin", "Shop ReadOnlyAccess"]
    );
    let session = app.session(0).clone();
    assert!(session.profile.is_default());
    assert_eq!(session.region, app.snapshot().default_region);
    app.start(session.id());
    app.state(session.id(), State::Active).await;
    assert!(app.credentials().contains("[default]"));
    assert!(app.credentials().contains("ASIAEXAMPLE"));

    // The tokens are in the keychain and nowhere else.
    assert_eq!(app.aws.keychain.len(), 1);
    assert!(!app.said.contains("HIDDEN"), "{}", app.said);
    let workspace = app.folder.path().join("paguri/workspace.json");
    assert!(!fs::read_to_string(workspace).unwrap().contains("HIDDEN"));
    assert!(!app.credentials().contains("HIDDEN-a"));

    // A restart knows who is logged in, and asks nobody.
    let asked = app.aws.asked.lock().unwrap().len();
    let mut app = app.restart().await;
    app.until(|s| s.integrations[0].1 == Link::LoggedIn).await;
    assert_eq!(app.aws.asked.lock().unwrap().len(), asked);
}

#[tokio::test(start_paused = true)]
async fn nothing_is_added_before_aws_knows_the_address() {
    let app = &mut App::new(Aws::new(HOUR, false));
    app.send(Command::AddIntegration {
        alias: " ".into(),
        start_url: "https://example.awsapps.com/start".into(),
        region: "eu-west-1".into(),
    });
    let wrong = (About::NewIntegration, Kind::WrongInput);
    assert_eq!(app.failure().await, wrong);

    app.aws.change(|a| a.portal = false);
    app.add();
    assert_eq!(app.failure().await, wrong);

    app.aws.change(|a| a.online = false);
    app.add();
    let offline = (About::NewIntegration, Kind::NoNetwork);
    assert_eq!(app.failure().await, offline);

    app.aws.change(|a| (a.online, a.portal) = (true, true));
    let entries = app.aws.keychain.lock();
    app.add();
    let locked = (About::NewIntegration, Kind::KeychainUnavailable);
    assert_eq!(app.failure().await, locked);
    app.aws.keychain.unlock(entries);

    assert!(app.quiet(MINUTE).await.is_empty());
    assert!(app.snapshot().integrations.is_empty());
    assert!(app.snapshot().login.is_none());
    assert_eq!(app.aws.keychain.len(), 0);
}

#[tokio::test(start_paused = true)]
async fn an_integration_stays_when_the_person_does_not_allow_it() {
    for (person, kind) in [
        (Person::Denies, Kind::AccessDenied),
        (Person::Waits, Kind::NotSignedIn),
    ] {
        let app = &mut App::new(Aws::new(HOUR, false));
        app.aws.change(|a| a.person = person);
        app.add();
        let (about, failed) = app.failure().await;
        app.idle(1).await;
        assert_eq!(about, About::Integration(app.id(), Step::LogIn));
        assert_eq!(failed, kind);
        assert_eq!(app.link(), Link::LoggedOut);

        app.aws.change(|a| a.person = Person::Allows);
        app.send(Command::Sync(app.id()));
        app.until(|s| !s.sessions.is_empty()).await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_login_can_be_cancelled() {
    let app = &mut App::new(Aws::new(HOUR, false));
    app.aws.change(|a| a.person = Person::Waits);
    // Before the code.
    app.add();
    app.send(Command::CancelLogIn);
    assert!(app.quiet(MINUTE).await.is_empty());
    assert!(app.snapshot().integrations.is_empty());
    // After it.
    app.add();
    app.until(|s| s.login.as_ref().is_some_and(|l| l.code.is_some()))
        .await;
    app.send(Command::CancelLogIn);
    app.aws.change(|a| a.person = Person::Allows);
    assert!(app.quiet(20 * MINUTE).await.is_empty());
    assert_eq!(app.link(), Link::LoggedOut);
    assert!(app.snapshot().sessions.is_empty());
}

#[tokio::test(start_paused = true)]
async fn no_roles_is_said() {
    let app = &mut App::new(Aws::new(HOUR, false));
    app.aws.change(|a| a.roles.clear());
    app.add();
    let told = app.told().await;
    app.idle(1).await;
    assert_eq!(told, Event::NoRoles(app.id()));
    assert_eq!(app.link(), Link::LoggedIn);
}

// Story 2: keep up with changes.

#[tokio::test(start_paused = true)]
async fn a_sync_brings_what_is_new_and_stops_what_is_gone() {
    let aws = Aws::new(8 * HOUR, false);
    many(&aws);
    let app = &mut App::synced(aws).await;
    let (kept, gone) = (app.session(0).clone(), app.session(1).id());
    let mut kept = kept;
    (kept.region, kept.pinned) = ("us-west-2".into(), true);
    app.send(Command::ChangeSession(kept.clone()));
    app.start(gone);
    app.state(gone, State::Active).await;

    app.aws.change(|a| {
        a.roles = vec![("Data Lake", DATA, "Admin"), ("Shop", ACCOUNT, "Audit")];
    });
    app.send(Command::Sync(app.id()));
    // Pressed twice: once is enough.
    app.send(Command::Sync(app.id()));
    app.until(|s| s.sessions.len() == 2).await;
    assert_eq!(app.sessions(), ["Data Lake Admin", "Shop Audit"]);
    kept.alias = "Data Lake".into();
    assert_eq!(*app.session(0), kept);
    assert!(!app.credentials().contains("ASIA"));
    assert_eq!(app.aws.asked_for("/assignment/accounts"), 2);
    assert_eq!(app.aws.asked_for(LOGIN), 1);
}

#[tokio::test(start_paused = true)]
async fn a_sync_that_fails_changes_nothing() {
    let aws = Aws::new(8 * HOUR, false);
    many(&aws);
    let app = &mut App::synced(aws).await;
    let active = app.session(0).id();
    app.start(active);
    app.state(active, State::Active).await;
    let before = app.snapshot().sessions.clone();
    let about = About::Integration(app.id(), Step::Sync);

    app.aws.change(|a| {
        a.roles.remove(0);
        a.busy = Some(ACCOUNT);
    });
    app.send(Command::Sync(app.id()));
    assert_eq!(app.failure().await, (about, Kind::SlowedDown));
    app.idle(1).await;
    assert_eq!(app.snapshot().sessions, before);

    // The list is there, but it cannot be saved.
    app.aws.change(|a| a.busy = None);
    let workspace = app.folder.path().join("paguri/workspace.json");
    let content = fs::read(&workspace).unwrap();
    fs::write(&workspace, "broken").unwrap();
    app.send(Command::Sync(app.id()));
    assert_eq!(app.failure().await, (about, Kind::AwsFileNotWritable));
    app.idle(1).await;
    assert_eq!(app.snapshot().sessions, before);
    assert!(app.credentials().contains("ASIA"));
    fs::write(&workspace, content).unwrap();
}

#[tokio::test(start_paused = true)]
async fn logins_come_one_after_the_other() {
    let app = &mut App::synced(Aws::new(60, false)).await;
    app.add();
    app.idle(2).await;
    assert!(app.quiet(2 * MINUTE).await.is_empty());
    app.aws
        .change(|a| (a.life, a.person) = (HOUR, Person::Waits));
    let ids: Vec<_> = app
        .snapshot()
        .integrations
        .iter()
        .map(|(i, _)| i.id())
        .collect();
    let asked = app.aws.asked_for(LOGIN);
    for id in &ids {
        app.send(Command::Sync(*id));
    }
    assert!(app.quiet(MINUTE).await.is_empty());
    assert_eq!(app.aws.asked_for(LOGIN), asked + 1);
    assert!(
        app.snapshot()
            .integrations
            .iter()
            .all(|(_, l)| *l == Link::Busy)
    );
    let first = app.snapshot().login.clone().unwrap().integration;

    app.aws.change(|a| a.person = Person::Allows);
    app.until(|s| s.login.as_ref().is_some_and(|l| l.integration != first))
        .await;
    app.idle(2).await;
    assert_eq!(app.aws.asked_for(LOGIN), asked + 2);

    // Cancel ends those that wait as well.
    app.aws.change(|a| a.person = Person::Waits);
    for id in &ids {
        app.send(Command::LogIn(*id));
    }
    app.until(|s| s.login.is_some()).await;
    app.send(Command::CancelLogIn);
    assert!(app.quiet(MINUTE).await.is_empty());
    assert!(app.snapshot().login.is_none());
    assert_eq!(app.link(), Link::LoggedIn, "the old login still works");
}

// Story 3: the login ends.

#[tokio::test(start_paused = true)]
async fn a_start_logs_in_first() {
    let aws = Aws::new(20 * 60, false);
    many(&aws);
    let app = &mut App::synced(aws).await;
    assert!(
        app.quiet(30 * MINUTE).await.is_empty(),
        "nothing was active"
    );
    assert_eq!(app.link(), Link::LoggedOut);
    let mut sessions = Vec::new();
    for index in 0..2 {
        let mut session = app.session(index).clone();
        let profile = paguri_core::profile::ProfileName::new(format!("p{index}")).unwrap();
        app.send(Command::AddProfile(profile.clone()));
        session.profile = profile;
        sessions.push(session.id());
        app.send(Command::ChangeSession(session));
    }
    let logins = app.aws.asked_for(LOGIN);
    app.aws.change(|a| a.person = Person::Waits);
    sessions.iter().for_each(|s| app.start(*s));
    app.until(|s| s.login.as_ref().is_some_and(|l| l.code.is_some()))
        .await;
    assert!(
        app.snapshot()
            .sessions
            .contains_state(sessions[1], State::Pending)
    );

    // Cancel gives them up without a word; a failure is said once.
    app.send(Command::CancelLogIn);
    app.state(sessions[0], State::Inactive).await;
    app.aws.change(|a| a.person = Person::Denies);
    sessions.iter().for_each(|s| app.start(*s));
    let about = About::Integration(app.id(), Step::LogIn);
    assert_eq!(app.failure().await, (about, Kind::AccessDenied));
    assert!(app.quiet(MINUTE).await.is_empty());
    assert!(
        app.snapshot()
            .sessions
            .iter()
            .all(|(_, s)| *s == State::Inactive)
    );

    // The list of roles fails, the sessions start all the same.
    app.aws
        .change(|a| (a.person, a.busy) = (Person::Allows, Some(ACCOUNT)));
    sessions.iter().for_each(|s| app.start(*s));
    let both = |s: &Snapshot| {
        sessions
            .iter()
            .all(|i| s.sessions.contains_state(*i, State::Active))
    };
    app.until(both).await;
    assert_eq!(app.aws.asked_for(LOGIN), logins + 3);
}

#[tokio::test(start_paused = true)]
async fn a_start_logs_in_only_once() {
    let app = &mut App::synced(Aws::new(8 * HOUR, false)).await;
    // AWS refuses every token.
    app.aws.change(|a| a.revoked = usize::MAX);
    let session = app.session(0).id();
    app.start(session);
    let told = [app.failure().await, app.failure().await];
    let sync = About::Integration(app.id(), Step::Sync);
    assert!(told.contains(&(About::Session(session), Kind::NotSignedIn)));
    assert!(told.contains(&(sync, Kind::NotSignedIn)));
    assert!(app.quiet(MINUTE).await.is_empty());
    assert_eq!(app.aws.asked_for(LOGIN), 2);
    assert!(
        app.snapshot()
            .sessions
            .contains_state(session, State::Inactive)
    );
}

#[tokio::test(start_paused = true)]
async fn the_end_is_said_before_and_when_it_comes() {
    let app = &mut App::synced(Aws::new(60 * 60, false)).await;
    let session = app.session(0).id();
    let ends = app.aws.clock.now() + 60 * MINUTE;
    app.start(session);
    app.state(session, State::Active).await;
    let Event::LoginEnds {
        integration,
        ends_at,
        active,
    } = app.told().await
    else {
        panic!("{}", app.said)
    };
    assert_eq!((integration, active), (app.id(), 1));
    let near = |a: std::time::SystemTime, b| a.max(b).duration_since(a.min(b)).unwrap() < MINUTE;
    assert!(near(ends_at, ends));
    assert!(near(app.aws.clock.now(), ends - 15 * MINUTE));
    app.quiet(MINUTE).await;
    assert!(!app.snapshot().needs_login, "it still works");

    let ended = Event::LoginEnded {
        integration: app.id(),
        stopped: vec![session],
    };
    assert_eq!(app.told().await, ended, "said once");
    assert!(near(app.aws.clock.now(), ends));
    assert!(!app.credentials().contains("ASIA"));
    assert!(app.quiet(60 * MINUTE).await.is_empty());
    assert_eq!(app.link(), Link::LoggedOut);
    assert_eq!(app.aws.asked_for(LOGIN), 1, "no browser by itself");
    assert_eq!(app.snapshot().stopped, [session]);
    assert!(app.snapshot().needs_login);

    // The login brings nothing back by itself, but nothing is needed any more.
    app.send(Command::LogIn(app.id()));
    app.until(|s| !s.needs_login).await;
    app.quiet(MINUTE).await;
    assert_eq!(app.snapshot().stopped, [session]);
    app.start(session);
    app.until(|s| s.stopped.is_empty()).await;

    // Whoever logs out knows it.
    assert!(matches!(app.told().await, Event::LoginEnds { .. }));
    assert!(matches!(app.told().await, Event::LoginEnded { .. }));
    app.until(|s| s.needs_login).await;
    app.send(Command::LogOut(app.id()));
    app.until(|s| !s.needs_login && s.stopped.is_empty()).await;
}

#[tokio::test(start_paused = true)]
async fn what_the_person_stops_needs_no_login() {
    let app = &mut App::synced(Aws::new(8 * HOUR, false)).await;
    let session = app.session(0).id();
    app.start(session);
    app.state(session, State::Active).await;
    app.send(Command::Stop(session));
    app.state(session, State::Inactive).await;
    assert!(app.snapshot().stopped.is_empty());
    app.start(session);
    app.state(session, State::Active).await;
    app.send(Command::LogOut(app.id()));
    app.until(|s| s.sessions.is_empty()).await;
    assert!(app.snapshot().stopped.is_empty() && !app.snapshot().needs_login);
}

#[tokio::test(start_paused = true)]
async fn a_session_that_starts_late_is_told_too() {
    let app = &mut App::synced(Aws::new(20 * 60, false)).await;
    assert!(app.quiet(10 * MINUTE).await.is_empty());
    app.start(app.session(0).id());
    assert!(matches!(
        app.told().await,
        Event::LoginEnds { active: 1, .. }
    ));
    // A new login: nothing ends.
    app.aws.change(|a| a.life = 8 * HOUR);
    app.send(Command::LogIn(app.id()));
    assert!(app.quiet(60 * MINUTE).await.is_empty());
    assert_eq!(app.link(), Link::LoggedIn);
    assert_eq!(app.snapshot().sessions[0].1, State::Active);
}

#[tokio::test(start_paused = true)]
async fn a_login_that_can_be_extended_goes_on() {
    let app = &mut App::synced(Aws::new(20 * 60, true)).await;
    app.start(app.session(0).id());
    assert!(app.quiet(5 * 60 * MINUTE).await.is_empty());
    assert_eq!(app.snapshot().sessions[0].1, State::Active);
    assert!(app.aws.asked_for(REFRESH) >= 5);

    // Until AWS refuses.
    app.aws.change(|a| a.extends = false);
    assert!(matches!(app.told().await, Event::LoginEnds { .. }));
    assert!(matches!(app.told().await, Event::LoginEnded { .. }));
}

#[tokio::test(start_paused = true)]
async fn without_a_network_the_login_does_not_end() {
    let app = &mut App::synced(Aws::new(20 * 60, true)).await;
    app.start(app.session(0).id());
    app.until(|s| s.sessions[0].1 == State::Active).await;
    app.aws.change(|a| a.online = false);
    assert!(app.quiet(30 * MINUTE).await.is_empty());
    assert_eq!(app.link(), Link::LoggedIn);
    app.aws.change(|a| a.online = true);
    assert!(app.quiet(60 * MINUTE).await.is_empty());
    assert_eq!(app.snapshot().sessions[0].1, State::Active);
}

#[tokio::test(start_paused = true)]
async fn a_login_that_aws_ends_stops_its_sessions_only() {
    let app = &mut App::synced(Aws::new(8 * HOUR, false)).await;
    app.add();
    app.idle(2).await;
    let mut second = app.session(1).clone();
    let profile = paguri_core::profile::ProfileName::new("other").unwrap();
    app.send(Command::AddProfile(profile.clone()));
    second.profile = profile;
    app.send(Command::ChangeSession(second.clone()));
    let first = app.session(0).id();
    app.start(first);
    app.start(second.id());
    app.quiet(MINUTE).await;
    app.aws.change(|a| a.revoked = 1);
    let ended = Event::LoginEnded {
        integration: app.id(),
        stopped: vec![first],
    };
    assert_eq!(app.told().await, ended);
    app.quiet(MINUTE).await;
    assert!(
        app.snapshot()
            .sessions
            .contains_state(second.id(), State::Active)
    );
    assert_eq!(app.snapshot().integrations[1].1, Link::LoggedIn);
}

#[tokio::test(start_paused = true)]
async fn asleep_past_the_end() {
    let app = &mut App::synced(Aws::new(2 * HOUR, false)).await;
    app.start(app.session(0).id());
    app.until(|s| s.sessions[0].1 == State::Active).await;
    app.aws.clock.sleep(10 * 60 * MINUTE);
    assert!(matches!(app.told().await, Event::LoginEnded { .. }));
    assert!(app.quiet(MINUTE).await.is_empty(), "one message");
    assert!(!app.credentials().contains("ASIA"));
}

// Story 4: rename and leave.

#[tokio::test(start_paused = true)]
async fn a_logout_removes_the_sessions_and_a_sync_brings_them_back() {
    let app = &mut App::synced(Aws::new(8 * HOUR, false)).await;
    let id = app.id();
    app.send(Command::RenameIntegration {
        integration: id,
        alias: "Labs".into(),
    });
    let mut session = app.session(0).clone();
    (session.region, session.pinned) = ("us-west-2".into(), true);
    app.send(Command::ChangeSession(session.clone()));
    app.start(session.id());
    app.state(session.id(), State::Active).await;
    assert_eq!(app.snapshot().integrations[0].0.alias, "Labs");

    app.send(Command::LogOut(id));
    app.until(|s| s.sessions.is_empty()).await;
    assert_eq!(app.link(), Link::LoggedOut);
    assert_eq!(app.aws.asked_for("/logout"), 1);
    assert_eq!(app.aws.keychain.len(), 0);
    assert!(!app.credentials().contains("ASIA"));

    app.send(Command::Sync(id));
    app.until(|s| !s.sessions.is_empty()).await;
    assert!(app.session(0).pinned);
    assert_eq!(app.session(0).region, "us-west-2");
}

#[tokio::test(start_paused = true)]
async fn a_deleted_integration_leaves_nothing() {
    for online in [true, false] {
        let app = &mut App::synced(Aws::new(8 * HOUR, false)).await;
        let id = app.id();
        app.start(app.session(0).id());
        app.until(|s| s.sessions[0].1 == State::Active).await;
        app.aws.change(|a| a.online = online);
        app.send(Command::DeleteIntegration(id));
        if !online {
            let about = About::Integration(id, Step::LogOut);
            assert_eq!(app.failure().await, (about, Kind::NoNetwork));
        }
        app.until(|s| s.integrations.is_empty() && s.sessions.is_empty())
            .await;
        assert_eq!(app.aws.keychain.len(), 0);
        assert!(!app.credentials().contains("ASIA"));
    }
}

#[tokio::test(start_paused = true)]
async fn a_login_that_cannot_be_removed_keeps_its_integration() {
    let app = &mut App::synced(Aws::new(8 * HOUR, false)).await;
    let entries = app.aws.keychain.lock();
    let id = app.id();
    for command in [Command::LogOut(id), Command::DeleteIntegration(id)] {
        app.send(command);
        let about = About::Integration(id, Step::LogOut);
        assert_eq!(app.failure().await, (about, Kind::KeychainUnavailable));
        app.quiet(MINUTE).await;
        assert_eq!(app.snapshot().sessions.len(), 1);
        assert_eq!(app.link(), Link::LoggedIn);
    }
    app.aws.keychain.unlock(entries);
    app.send(Command::DeleteIntegration(id));
    app.until(|s| s.integrations.is_empty()).await;
}

#[tokio::test(start_paused = true)]
async fn a_logout_cancels_what_runs() {
    let app = &mut App::synced(Aws::new(8 * HOUR, false)).await;
    let id = app.id();
    // During a login.
    app.aws.change(|a| a.person = Person::Waits);
    app.send(Command::LogIn(id));
    app.until(|s| s.login.is_some()).await;
    app.send(Command::LogOut(id));
    app.aws.change(|a| a.person = Person::Allows);
    assert!(app.quiet(MINUTE).await.is_empty());
    assert_eq!(app.link(), Link::LoggedOut);
    assert_eq!(app.aws.keychain.len(), 0);

    // While the login is kept or the roles are fetched, at whatever moment.
    for step in 0..40 {
        app.send(Command::LogIn(id));
        for _ in 0..step {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        app.send(Command::LogOut(id));
        // A start meanwhile does not log in again.
        app.quiet(MINUTE).await;
        assert_eq!(app.link(), Link::LoggedOut, "{step}");
        assert_eq!(app.aws.keychain.len(), 0, "{step}");
        assert!(app.snapshot().sessions.is_empty(), "{step}");
    }
}

/// AWS refuses the login that was replaced while a session waited for its answer.
#[tokio::test(start_paused = true)]
async fn a_refusal_of_an_older_login_ends_nothing() {
    type Reply = oneshot::Sender<Result<Keys, Error>>;
    let aws = Aws::new(8 * HOUR, false);
    let (asked, mut requests) = mpsc::unbounded_channel::<Reply>();
    let source: Source = Arc::new(move |_, _| {
        let (reply, answer) = oneshot::channel();
        asked.send(reply).unwrap();
        Box::pin(async move { answer.await.unwrap() })
    });
    let refused = || Err(paguri_aws::Error::NotSignedIn.into());
    let clock = aws.clock.clone();
    let keys = |life: Duration| {
        let ends_at = clock.now() + life;
        Ok(Keys::new("ASIA1".into(), "s".into(), "t".into(), ends_at).unwrap())
    };
    let sso = aws.sso();
    let app = &mut App::with(aws, tempfile::tempdir().unwrap(), sso, source);
    app.add();
    app.idle(1).await;
    let (id, session) = (app.id(), app.session(0).id());

    // A start.
    app.start(session);
    let old = requests.recv().await.unwrap();
    app.send(Command::LogIn(id));
    assert!(app.quiet(MINUTE).await.is_empty());
    assert_eq!(app.aws.asked_for(LOGIN), 2);
    let _ = old.send(refused());
    let new = requests.recv().await.unwrap();
    let _ = new.send(keys(60 * MINUTE));
    app.state(session, State::Active).await;

    // A renewal.
    let mut old = None;
    while old.is_none() {
        assert!(app.quiet(MINUTE).await.is_empty());
        old = requests.try_recv().ok();
    }
    app.send(Command::LogIn(id));
    assert!(app.quiet(MINUTE).await.is_empty());
    let _ = old.unwrap().send(refused());
    assert!(app.quiet(MINUTE).await.is_empty());
    let new = requests.try_recv().expect("asked again");
    let _ = new.send(keys(60 * MINUTE));
    assert!(app.quiet(10 * MINUTE).await.is_empty());
    assert!(
        app.snapshot()
            .sessions
            .contains_state(session, State::Active)
    );
    assert_eq!(app.link(), Link::LoggedIn);
    assert_eq!(
        app.aws.asked_for(LOGIN),
        3,
        "only what the person asked for"
    );
}
