//! The user stories of 012, with a stand-in for the browser, the page of the company and AWS.

mod common;

use std::fs;
use std::sync::Arc;
use std::time::Duration;

use paguri_core::address::AddressId;
use paguri_core::aws_files::{Agreement, Paths};
use paguri_core::profile::ProfileName;
use paguri_core::session::{Access, Draft, SessionId, State};
use paguri_service::browser::Closed;
use paguri_service::{
    About, Command, Commands, Config, Error, Event, Link, LoginWindow, Snapshot, prepare,
};
use tokio::sync::mpsc;

use common::{Aws, Company, HOUR, PAGE, role};

const SECOND: Duration = Duration::from_secs(1);
const MINUTE: Duration = Duration::from_secs(60);

fn form(alias: &str, profile: &str) -> Draft {
    with_role(alias, profile, role("Developer").role_arn)
}

fn with_role(alias: &str, profile: &str, role_arn: String) -> Draft {
    Draft {
        alias: alias.into(),
        profile: ProfileName::new(profile).unwrap(),
        region: "ap-southeast-1".into(),
        access: Access::Federated {
            url: PAGE.into(),
            role_arn,
            provider_arn: role("Developer").provider_arn,
        },
    }
}

struct App {
    aws: Aws,
    company: Company,
    paths: Paths,
    folder: tempfile::TempDir,
    commands: Commands,
    events: mpsc::UnboundedReceiver<Event>,
    runner: tokio::task::JoinHandle<()>,
    said: String,
    now: Snapshot,
}

impl App {
    /// Shop with the profile `shop`, Data with `data`; both log in on the same page.
    async fn new() -> Self {
        let aws = Aws::new(HOUR, true);
        let company = Company::new(&aws);
        let mut app = Self::open(aws, company, tempfile::tempdir().unwrap()).await;
        for draft in [form("Shop", "shop"), form("Data", "data")] {
            app.send(Command::CreateSession { draft, keys: None });
        }
        app.until(|s| s.sessions.len() == 2).await;
        app
    }

    async fn open(aws: Aws, company: Company, folder: tempfile::TempDir) -> Self {
        let paths = Paths::new(None, None, folder.path());
        let sso = aws.sso();
        let saml = company.saml(&folder.path().join("paguri"));
        let clock = aws.clock.clone();
        let config = Config {
            folder: folder.path().join("paguri"),
            paths: paths.clone(),
            program: std::env::current_exe().unwrap(),
            source: saml.source(sso.source()),
            sso,
            saml,
            iam: common::iam(),
            updates: None,
            now: Arc::new(move || clock.now()),
        };
        let (commands, runner) = prepare(config).unwrap();
        let mut events = commands.listen();
        let runner = tokio::spawn(runner.run());
        let Some(Event::Changed(now)) = events.recv().await else {
            panic!("no snapshot")
        };
        Self {
            aws,
            company,
            paths,
            folder,
            commands,
            events,
            runner,
            said: String::new(),
            now,
        }
    }

    /// With a login, and Shop active.
    async fn active() -> Self {
        let mut app = Self::new().await;
        app.log_in().await;
        app
    }

    fn send(&self, command: Command) {
        self.commands.send(command);
    }

    fn id(&self, alias: &str) -> SessionId {
        let mut sessions = self.now.sessions.iter();
        let found = sessions.find(|(s, _)| s.alias == alias);
        found.expect(alias).0.id()
    }

    fn address(&self) -> AddressId {
        self.now.addresses[0].0.id()
    }

    fn start(&self, alias: &str) {
        self.agree(alias, None);
    }

    fn agree(&self, alias: &str, agreement: Option<Agreement>) {
        let session = self.id(alias);
        self.send(Command::Start { session, agreement });
    }

    async fn event(&mut self) -> Event {
        let event = tokio::time::timeout(48 * 60 * MINUTE, self.events.recv()).await;
        let event = event.expect("an event").expect("a service");
        self.said += &format!("{event:?}\n");
        if let Event::Changed(snapshot) = &event {
            self.now = snapshot.clone();
        }
        event
    }

    /// Until the wanted state; every other event on the way is a failure of the test.
    async fn until(&mut self, wanted: impl Fn(&Snapshot) -> bool) {
        while !wanted(&self.now) {
            let event = self.event().await;
            let expected = matches!(event, Event::Changed(_) | Event::Saved(_));
            assert!(expected, "{event:?}");
        }
    }

    /// The next event that is not a snapshot.
    async fn other(&mut self) -> Event {
        loop {
            match self.event().await {
                Event::Changed(_) | Event::Saved(_) => {}
                other => return other,
            }
        }
    }

    async fn state(&mut self, alias: &str, state: State) {
        let id = self.id(alias);
        self.until(|s| {
            s.sessions
                .iter()
                .any(|(s, is)| s.id() == id && *is == state)
        })
        .await;
    }

    /// Lets time pass; nothing but snapshots may come.
    async fn quiet(&mut self, time: Duration) {
        let end = tokio::time::Instant::now() + time;
        while let Ok(event) = tokio::time::timeout_at(end, self.events.recv()).await {
            let event = event.unwrap();
            match event {
                Event::Changed(snapshot) => self.now = snapshot,
                Event::Saved(_) => {}
                other => panic!("{other:?}"),
            }
        }
    }

    async fn window(&mut self) {
        let window = LoginWindow {
            address: self.address(),
            getting: false,
        };
        self.until(|s| s.window == Some(window)).await;
        self.quiet(SECOND).await;
        assert_eq!(self.company.page().open, 1);
    }

    /// Starts Shop, and the person logs in.
    async fn log_in(&mut self) {
        self.start("Shop");
        self.window().await;
        self.company.page().logged_in = true;
        self.send(Command::ContinueLogIn);
        self.state("Shop", State::Active).await;
    }

    fn credentials(&self) -> String {
        fs::read_to_string(&self.paths.credentials).unwrap_or_default()
    }

    fn link(&self) -> Link {
        self.now.addresses[0].1
    }
}

// Story 1

#[tokio::test(start_paused = true)]
async fn a_first_start_opens_a_window_and_goes_on_with_continue() {
    let mut app = App::new().await;
    assert_eq!(app.now.addresses.len(), 1);
    assert_eq!(app.link(), Link::LoggedOut);
    app.start("Shop");
    app.window().await;
    assert_eq!(app.link(), Link::Busy);
    assert_eq!(app.company.page().silent, 0, "nothing to try before it");
    app.send(Command::ShowLogInWindow);

    app.company.page().logged_in = true;
    app.quiet(10 * MINUTE).await;
    assert_eq!(app.company.page().open, 1, "it waits for the person");
    app.send(Command::ContinueLogIn);
    app.send(Command::ContinueLogIn);
    app.until(|s| s.window.is_some_and(|w| w.getting)).await;
    app.state("Shop", State::Active).await;
    assert_eq!(app.now.window, None);
    assert_eq!(app.link(), Link::LoggedIn);
    assert!(app.credentials().contains("[shop]"));
    {
        let page = app.company.page();
        let counts = (
            page.windows,
            page.open,
            page.shown,
            page.silent,
            page.running,
        );
        assert_eq!(counts, (1, 0, 1, 1, 0));
        assert_eq!(page.asked.len(), 1, "one response, used once");
        assert!(page.asked[0].url.contains("sts.ap-southeast-1."));
    }

    // It is remembered, and the next start has no window.
    app.send(Command::ShutDown);
    app.runner.await.unwrap();
    let mut app = App::open(app.aws, app.company, app.folder).await;
    assert_eq!(app.link(), Link::LoggedIn);
    app.start("Shop");
    app.state("Shop", State::Active).await;
    assert_eq!(app.company.page().windows, 1);
}

#[tokio::test(start_paused = true)]
async fn a_closed_window_goes_on_or_ends_without_an_error() {
    let mut app = App::new().await;
    app.start("Shop");
    app.window().await;
    app.company.close_window();
    app.until(|s| s.window.is_some_and(|w| w.getting)).await;
    app.state("Shop", State::Inactive).await;
    assert_eq!(app.now.window, None);
    app.quiet(MINUTE).await;

    app.start("Shop");
    app.window().await;
    app.company.page().logged_in = true;
    app.company.close_window();
    app.state("Shop", State::Active).await;
}

#[tokio::test(start_paused = true)]
async fn a_window_that_closes_by_itself_goes_on_without_the_person() {
    let mut app = App::new().await;
    app.company.page().why = Closed::LoggedIn;
    app.start("Shop");
    app.window().await;
    app.company.page().logged_in = true;
    app.company.close_window();
    app.state("Shop", State::Active).await;
    assert_eq!(app.now.window, None);
    let page = app.company.page();
    assert_eq!((page.windows, page.silent), (1, 1));
}

#[tokio::test(start_paused = true)]
async fn a_window_that_closed_by_mistake_says_so() {
    let mut app = App::new().await;
    app.company.page().why = Closed::LoggedIn;
    app.start("Shop");
    app.window().await;
    app.company.close_window();
    let about = About::Address(app.address());
    let error = Error::LoginNotFinished;
    assert_eq!(app.other().await, Event::Failed { about, error });
    app.state("Shop", State::Inactive).await;
}

#[tokio::test(start_paused = true)]
async fn cancel_ends_the_start_and_the_browser() {
    let mut app = App::new().await;
    app.start("Shop");
    app.window().await;
    app.send(Command::CancelLogIn);
    app.state("Shop", State::Inactive).await;
    app.quiet(SECOND).await;
    assert_eq!(app.company.page().open, 0);

    // Also after Continue.
    app.start("Shop");
    app.window().await;
    app.send(Command::ContinueLogIn);
    app.until(|s| s.window.is_some_and(|w| w.getting)).await;
    app.quiet(2 * SECOND).await;
    assert_eq!(app.company.page().running, 1);
    app.send(Command::CancelLogIn);
    app.state("Shop", State::Inactive).await;
    app.quiet(MINUTE).await;
    assert_eq!(app.company.page().running, 0);
}

#[tokio::test(start_paused = true)]
async fn continue_without_a_login_says_so() {
    let mut app = App::new().await;
    app.start("Shop");
    app.window().await;
    app.send(Command::ContinueLogIn);
    let about = About::Address(app.address());
    let error = Error::LoginNotFinished;
    assert_eq!(app.other().await, Event::Failed { about, error });
    app.state("Shop", State::Inactive).await;
}

#[tokio::test(start_paused = true)]
async fn a_company_waits_behind_a_single_sign_on_login() {
    let mut app = App::new().await;
    app.aws.change(|b| b.person = common::Person::Waits);
    app.send(Command::AddIntegration {
        alias: "Example Corp".into(),
        start_url: "https://example.awsapps.com/start".into(),
        region: "eu-west-1".into(),
    });
    app.until(|s| s.login.as_ref().is_some_and(|l| l.code.is_some()))
        .await;
    app.start("Shop");
    app.quiet(MINUTE).await;
    assert!(app.now.window.is_none());
    assert_eq!(app.company.page().windows, 0);
    app.aws.change(|b| b.person = common::Person::Allows);
    app.until(|s| s.window.is_some()).await;
    assert!(app.now.login.is_none());
}

#[tokio::test(start_paused = true)]
async fn an_edited_session_restarts_unless_only_its_name_changed() {
    let mut app = App::active().await;
    let session = app.id("Shop");
    let before = app.company.page().silent;
    let new = form("Shop Production", "shop");
    app.send(Command::EditSession {
        session,
        draft: new,
        keys: None,
    });
    app.until(|s| s.sessions[0].0.alias == "Shop Production")
        .await;
    app.quiet(MINUTE).await;
    assert_eq!(app.company.page().silent, before);

    let new = with_role("Shop Production", "shop-prod", role("ReadOnly").role_arn);
    app.send(Command::EditSession {
        session,
        draft: new,
        keys: None,
    });
    app.state("Shop Production", State::Pending).await;
    app.state("Shop Production", State::Active).await;
    let credentials = app.credentials();
    assert!(credentials.contains("[shop-prod]") && !credentials.contains("[shop]"));
    assert!(
        app.company
            .page()
            .asked
            .last()
            .unwrap()
            .body
            .contains("ReadOnly")
    );

    let new = with_role("Shop Production", "shop-prod", "ReadOnly".into());
    app.send(Command::EditSession {
        session,
        draft: new,
        keys: None,
    });
    let Event::Failed { about, .. } = app.other().await else {
        panic!()
    };
    assert_eq!(about, About::SessionForm);
    app.quiet(MINUTE).await;
    assert_eq!(app.now.sessions[0].1, State::Active);
}

// Story 2

#[tokio::test(start_paused = true)]
async fn keys_are_renewed_without_a_window() {
    let mut app = App::active().await;
    app.start("Data");
    app.state("Data", State::Active).await;
    app.quiet(9 * 60 * MINUTE).await;
    let page = app.company.page();
    assert_eq!(page.windows, 1);
    assert!(page.silent > 2 * 9, "{}", page.silent);
}

/// 008: a company is not asked for while AWS cannot be reached.
#[tokio::test(start_paused = true)]
async fn an_outage_is_not_a_login_that_ended() {
    let mut app = App::active().await;
    app.quiet(45 * MINUTE).await;
    let silent = app.company.page().silent;
    app.company.page().online = false;
    assert!(matches!(app.other().await, Event::NoNetwork { .. }));
    app.quiet(5 * 60 * MINUTE).await;
    assert_eq!(app.now.sessions[0].1, State::Active);
    assert_eq!(app.link(), Link::LoggedIn);
    assert_eq!(app.company.page().silent, silent, "no browser");

    // A start says so, and opens no window.
    app.start("Data");
    let Event::Failed { error, .. } = app.other().await else {
        panic!()
    };
    assert_eq!(error, Error::Aws(paguri_aws::Error::NoNetwork));
    app.company.page().online = true;
    assert_eq!(app.other().await, Event::NetworkBack);
    app.quiet(30 * MINUTE).await;
    assert_eq!(app.company.page().windows, 1);
}

/// 008: the page may be behind a VPN that is not there yet.
#[tokio::test(start_paused = true)]
async fn after_a_sleep_the_page_has_a_minute() {
    let mut app = App::active().await;
    app.company.page().logged_in = false;
    app.aws.clock.sleep(8 * 60 * MINUTE);
    app.quiet(55 * SECOND).await;
    app.company.page().logged_in = true;
    app.quiet(5 * MINUTE).await;
    assert_eq!(app.now.sessions[0].1, State::Active);

    app.company.page().logged_in = false;
    app.aws.clock.sleep(8 * 60 * MINUTE);
    assert!(matches!(app.other().await, Event::LoginNeeded { .. }));
    app.state("Shop", State::Inactive).await;
    app.quiet(MINUTE).await;
}

#[tokio::test(start_paused = true)]
async fn two_starts_at_once_share_one_window() {
    let mut app = App::new().await;
    app.start("Shop");
    app.start("Data");
    app.window().await;
    app.company.page().logged_in = true;
    app.send(Command::ContinueLogIn);
    app.state("Shop", State::Active).await;
    app.state("Data", State::Active).await;
    let page = app.company.page();
    assert_eq!((page.windows, page.asked.len()), (1, 2));
}

#[tokio::test(start_paused = true)]
async fn a_login_that_ended_meanwhile_opens_one_window() {
    let mut app = App::active().await;
    app.send(Command::Stop(app.id("Shop")));
    app.state("Shop", State::Inactive).await;
    app.company.page().logged_in = false;
    app.start("Shop");
    app.start("Data");
    app.window().await;
    assert_eq!(app.company.page().windows, 2);
    app.company.page().logged_in = true;
    app.send(Command::ContinueLogIn);
    app.state("Shop", State::Active).await;
    app.state("Data", State::Active).await;
    assert_eq!(app.company.page().windows, 2);
}

#[tokio::test(start_paused = true)]
async fn one_failure_says_nothing_and_the_second_asks_for_a_login() {
    let mut app = App::active().await;
    app.quiet(45 * MINUTE).await;
    app.company.page().logged_in = false;
    let Event::LoginNeeded {
        address,
        ends_at,
        sessions,
    } = app.other().await
    else {
        panic!("{}", app.said)
    };
    assert_eq!((address, sessions), (app.address(), vec![app.id("Shop")]));
    let left = ends_at.duration_since(app.aws.clock.now()).unwrap();
    assert!(left > 8 * MINUTE, "{left:?}");
    app.quiet(MINUTE).await;
    assert_eq!(app.now.sessions[0].1, State::Active, "the keys still work");
    assert!(app.now.needs_login && app.now.stopped.is_empty());
    assert_eq!(app.company.page().windows, 1, "no window by itself");
    assert_eq!(app.link(), Link::LoggedOut);

    app.send(Command::LogInToAddress(address));
    app.until(|s| s.window.is_some()).await;
    app.quiet(MINUTE).await;
    app.company.page().logged_in = true;
    app.send(Command::ContinueLogIn);
    app.quiet(3 * 60 * MINUTE).await;
    assert_eq!(app.now.sessions[0].1, State::Active, "it went on");
    assert!(!app.now.needs_login);
    assert_eq!(app.company.page().windows, 2);
    assert_eq!(app.link(), Link::LoggedIn);

    // The next end is said again.
    app.company.page().logged_in = false;
    assert!(matches!(app.other().await, Event::LoginNeeded { .. }));
}

#[tokio::test(start_paused = true)]
async fn a_network_that_was_away_for_a_moment_is_not_mentioned() {
    let mut app = App::active().await;
    app.quiet(45 * MINUTE).await;
    app.company.page().logged_in = false;
    let silent = app.company.page().silent;
    while app.company.page().silent == silent {
        app.quiet(SECOND).await;
    }
    app.company.page().logged_in = true;
    app.quiet(2 * 60 * MINUTE).await;
    assert_eq!(app.now.sessions[0].1, State::Active);
}

#[tokio::test(start_paused = true)]
async fn a_session_that_stopped_for_want_of_a_login_starts_after_it() {
    let mut app = App::active().await;
    app.company.page().logged_in = false;
    assert!(matches!(app.other().await, Event::LoginNeeded { .. }));
    app.state("Shop", State::Inactive).await;
    app.quiet(MINUTE).await;
    assert!(!app.credentials().contains("[shop]"));
    assert_eq!(app.now.stopped, [app.id("Shop")]);
    assert!(app.now.needs_login);
    app.send(Command::LogInToAddress(app.address()));
    app.window().await;
    app.company.page().logged_in = true;
    app.send(Command::ContinueLogIn);
    app.state("Shop", State::Active).await;
    assert!(app.now.stopped.is_empty() && !app.now.needs_login);

    app.company.page().logged_in = false;
    assert!(matches!(app.other().await, Event::LoginNeeded { .. }));
    app.until(|s| !s.stopped.is_empty()).await;
    app.send(Command::LogOutOfAddress(app.address()));
    app.until(|s| s.stopped.is_empty() && !s.needs_login).await;
}

#[tokio::test(start_paused = true)]
async fn after_a_sleep_past_the_end_one_try_is_made() {
    let mut app = App::active().await;
    app.aws.clock.sleep(3 * 60 * MINUTE);
    app.quiet(MINUTE).await;
    assert_eq!(app.now.sessions[0].1, State::Active);

    app.company.page().logged_in = false;
    app.aws.clock.sleep(3 * 60 * MINUTE);
    assert!(matches!(app.other().await, Event::LoginNeeded { .. }));
    app.state("Shop", State::Inactive).await;
    app.quiet(MINUTE).await;
}

#[tokio::test(start_paused = true)]
async fn a_browser_that_is_gone_for_a_while_is_tried_again() {
    let mut app = App::active().await;
    app.company.page().browser = false;
    let Event::Failed { error, .. } = app.other().await else {
        panic!()
    };
    assert_eq!(error, Error::NoBrowser);
    app.company.page().browser = true;
    app.quiet(60 * MINUTE).await;
    assert_eq!(app.now.sessions[0].1, State::Active);
}

// Story 3

#[tokio::test(start_paused = true)]
async fn another_role_can_be_chosen() {
    let mut app = App::new().await;
    let roles = vec![role("ReadOnly"), role("Other")];
    app.company.page().roles = Some(roles.clone());
    app.start("Shop");
    app.window().await;
    app.company.page().logged_in = true;
    app.send(Command::ContinueLogIn);
    let session = app.id("Shop");
    assert_eq!(app.other().await, Event::ChooseRole { session, roles });
    app.state("Shop", State::Inactive).await;
    assert!(
        app.company.page().asked.is_empty(),
        "AWS is not asked in vain"
    );

    app.send(Command::UseRole {
        session,
        role: role("ReadOnly"),
    });
    app.state("Shop", State::Active).await;
    assert_eq!(app.company.page().windows, 1);
    assert_eq!(app.now.sessions[0].0.kind, {
        let mut kind = app.now.sessions[1].0.kind.clone();
        if let paguri_core::session::SessionKind::Federated { role_arn, .. } = &mut kind {
            *role_arn = role("ReadOnly").role_arn;
        }
        kind
    });

    // Taken away while it runs.
    app.company.page().roles = Some(vec![role("Other")]);
    assert!(matches!(app.other().await, Event::ChooseRole { .. }));
    app.state("Shop", State::Inactive).await;

    app.send(Command::DeleteSession(session));
    app.until(|s| s.sessions.len() == 1).await;
    app.send(Command::UseRole {
        session,
        role: role("Other"),
    });
    app.quiet(MINUTE).await;
}

#[tokio::test(start_paused = true)]
async fn each_mistake_has_its_error() {
    let mut app = App::active().await;
    app.send(Command::Stop(app.id("Shop")));
    app.state("Shop", State::Inactive).await;
    type Change = fn(&mut common::Page);
    type Is = fn(&Error) -> bool;
    let mistakes: [(Change, Is); 5] = [
        (|p| p.roles = Some(Vec::new()), |e| *e == Error::NoRole),
        (
            |p| p.refuses = Some("IDPRejectedClaim"),
            |e| *e == Error::Aws(paguri_aws::Error::LoginRefused),
        ),
        (
            |p| p.refuses = Some("ExpiredTokenException"),
            |e| *e == Error::Aws(paguri_aws::Error::LoginTooOld),
        ),
        (
            |p| p.refuses = Some(""),
            |e| *e == Error::Aws(paguri_aws::Error::NoNetwork),
        ),
        (|p| p.browser = false, |e| *e == Error::NoBrowser),
    ];
    for (change, expected) in mistakes {
        change(&mut app.company.page());
        app.start("Shop");
        let Event::Failed { about, error } = app.other().await else {
            panic!()
        };
        assert_eq!(about, About::Session(app.id("Shop")));
        assert!(expected(&error), "{error:?}");
        app.state("Shop", State::Inactive).await;
        let mut page = app.company.page();
        (page.roles, page.refuses) = (None, None);
    }
    // Roles that only AWS can read are no mistake.
    app.company.page().browser = true;
    app.start("Shop");
    app.state("Shop", State::Active).await;
}

#[tokio::test(start_paused = true)]
async fn without_a_browser_no_window_waits() {
    let mut app = App::new().await;
    app.company.page().browser = false;
    app.start("Shop");
    let about = About::Address(app.address());
    let error = Error::NoBrowser;
    assert_eq!(app.other().await, Event::Failed { about, error });
    app.state("Shop", State::Inactive).await;
    assert_eq!(app.now.window, None);
}

// Story 4

#[tokio::test(start_paused = true)]
async fn an_entry_of_leapp_is_taken_over_with_the_question() {
    let mut app = App::new().await;
    fs::create_dir_all(app.paths.credentials.parent().unwrap()).unwrap();
    let old = "[shop]\naws_access_key_id = old\n";
    fs::write(&app.paths.credentials, old).unwrap();
    app.start("Shop");
    let Event::AskToReplace { question, .. } = app.other().await else {
        panic!()
    };
    app.quiet(MINUTE).await;
    assert_eq!(app.credentials(), old);
    assert_eq!(app.company.page().windows, 0, "asked before the login");

    app.agree("Shop", Some(question.agreement));
    app.window().await;
    app.company.page().logged_in = true;
    app.send(Command::ContinueLogIn);
    app.state("Shop", State::Active).await;
    assert!(app.credentials().contains("ASIAEXAMPLE"));
    let mut copy = app.paths.credentials.clone().into_os_string();
    copy.push(".before-paguri");
    assert_eq!(fs::read_to_string(copy).unwrap(), old);
    assert_eq!(app.company.page().windows, 1);
}

// Story 5

#[tokio::test(start_paused = true)]
async fn a_logout_stops_the_sessions_and_deletes_the_login() {
    let mut app = App::active().await;
    app.send(Command::LogOutOfAddress(app.address()));
    app.start("Shop");
    app.state("Shop", State::Inactive).await;
    app.until(|s| s.addresses[0].1 == Link::LoggedOut).await;
    assert_eq!(app.company.page().forgotten, 1);
    assert_eq!(app.credentials(), "");
    app.quiet(MINUTE).await;
    app.log_in().await;
    assert_eq!(app.company.page().windows, 2);

    // One that cannot be deleted is still there.
    app.company.page().deletes = false;
    app.send(Command::LogOutOfAddress(app.address()));
    assert!(matches!(app.other().await, Event::Failed { .. }));
    app.until(|s| s.addresses[0].1 == Link::LoggedIn).await;
}

#[tokio::test(start_paused = true)]
async fn a_logout_ends_a_login_that_waits() {
    let mut app = App::new().await;
    app.start("Shop");
    app.window().await;
    app.send(Command::LogOutOfAddress(app.address()));
    app.state("Shop", State::Inactive).await;
    app.until(|s| s.addresses[0].1 == Link::LoggedOut).await;
    assert_eq!(app.company.page().open, 0);
    assert_eq!(app.now.window, None);
}

#[tokio::test(start_paused = true)]
async fn an_address_is_edited_and_deleted() {
    let mut app = App::active().await;
    let address = app.address();
    app.send(Command::DeleteAddress(address));
    let Event::Failed { error, .. } = app.other().await else {
        panic!()
    };
    let expected = "Sessions use this address: Shop, Data";
    assert_eq!(error.to_string(), expected);

    let url = "https://new.example.com/saml".to_owned();
    app.send(Command::EditAddress {
        address,
        url: url.clone(),
    });
    app.until(|s| s.addresses[0].0.url() == url && s.window.is_some())
        .await;
    assert_eq!(app.company.page().forgotten, 1);
    app.company.page().logged_in = true;
    app.send(Command::ContinueLogIn);
    app.state("Shop", State::Active).await;

    app.send(Command::AddAddress(PAGE.into()));
    app.until(|s| s.addresses.len() == 2).await;
    let other = app.now.addresses[1].0.id();
    app.send(Command::EditAddress {
        address: other,
        url,
    });
    assert!(matches!(app.other().await, Event::Failed { .. }));
    app.send(Command::DeleteAddress(other));
    app.until(|s| s.addresses.len() == 1).await;
}

/// SC-005
#[tokio::test(start_paused = true)]
async fn nothing_of_a_login_comes_out() {
    let mut app = App::active().await;
    app.company.page().logged_in = false;
    app.other().await;
    app.company.page().logged_in = true;
    app.quiet(MINUTE).await;
    app.company.page().refuses = Some("IDPRejectedClaim");
    app.other().await;
    app.company.page().roles = Some(Vec::new());
    app.start("Data");
    app.other().await;
    let workspace = app.folder.path().join("paguri").join("workspace.json");
    let workspace = fs::read_to_string(workspace).unwrap();
    for text in [&app.said, &workspace] {
        assert!(!text.contains("HIDDEN"));
        assert!(!text.contains("SAMLResponse") && !text.contains("PFJlc3BvbnNl"));
    }
}
