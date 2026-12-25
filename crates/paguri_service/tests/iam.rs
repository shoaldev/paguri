//! The user stories of 007, and the web console of 010, with stand-ins for AWS, the keychain, the browser and the page of a
//! company.

mod common;

use std::fs;
use std::sync::Arc;
use std::time::Duration;

use paguri_core::aws_files::Paths;
use paguri_core::keys::AccessKeys;
use paguri_core::profile::ProfileName;
use paguri_core::session::{Access, Assumer, Draft, Session, SessionId, State};
use paguri_service::{
    About, AwsError, Command, Commands, Config, Error, Event, Kind, Passed, Purpose, Snapshot,
    prepare,
};
use tokio::sync::mpsc;

use common::{Aws, Company, HOUR, PAGE, Sts, role};

const SECOND: Duration = Duration::from_secs(1);
const MINUTE: Duration = Duration::from_secs(60);
const ID: &str = "AKIAHIDDENEXAMPLE";
const DEVICE: &str = "arn:aws:iam::111122223333:mfa/ada";

/// The alias is the profile too.
fn draft(alias: &str, access: Access) -> Draft {
    Draft {
        alias: alias.into(),
        profile: ProfileName::new(alias.to_lowercase()).unwrap(),
        region: "eu-west-1".into(),
        access,
    }
}

fn user(alias: &str, device: &str) -> Draft {
    let mfa_device = device.into();
    draft(alias, Access::User { mfa_device })
}

fn federated(alias: &str) -> Draft {
    let role = role("Developer");
    let access = Access::Federated {
        url: PAGE.into(),
        role_arn: role.role_arn,
        provider_arn: role.provider_arn,
    };
    draft(alias, access)
}

fn chained(alias: &str, assumer: &Session, name: &str) -> Draft {
    let access = Access::Chained {
        assumer: Assumer::of(assumer).unwrap(),
        role_arn: "arn:aws:iam::444455556666:role/Audit".into(),
        role_session_name: name.into(),
    };
    draft(alias, access)
}

fn keys() -> Option<AccessKeys> {
    Some(AccessKeys::new(ID, "HIDDEN-s").unwrap())
}

struct App {
    aws: Aws,
    company: Company,
    sts: Sts,
    paths: Paths,
    folder: tempfile::TempDir,
    commands: Commands,
    events: mpsc::UnboundedReceiver<Event>,
    runner: tokio::task::JoinHandle<()>,
    said: String,
    now: Snapshot,
}

impl App {
    async fn new() -> Self {
        let aws = Aws::new(8 * HOUR, false);
        let (company, sts) = (Company::new(&aws), Sts::new(&aws));
        Self::open(aws, company, sts, tempfile::tempdir().unwrap()).await
    }

    async fn open(aws: Aws, company: Company, sts: Sts, folder: tempfile::TempDir) -> Self {
        let paths = Paths::new(None, None, folder.path());
        let data = folder.path().join("paguri");
        let (sso, saml, iam) = (aws.sso(), company.saml(&data), sts.iam());
        let clock = aws.clock.clone();
        let config = Config {
            folder: data,
            paths: paths.clone(),
            program: std::env::current_exe().unwrap(),
            source: iam.source(saml.source(sso.source())),
            sso,
            saml,
            iam,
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
            sts,
            paths,
            folder,
            commands,
            events,
            runner,
            said: String::new(),
            now,
        }
    }

    /// The person quits and starts Paguri.
    async fn restart(self) -> Self {
        self.send(Command::ShutDown);
        self.runner.await.unwrap();
        let mut app = Self::open(self.aws, self.company, self.sts, self.folder).await;
        app.said = self.said;
        app
    }

    /// With the IAM User CI, which has a device.
    async fn with_user() -> Self {
        let mut app = Self::new().await;
        app.create(user("CI", DEVICE)).await;
        app
    }

    /// Example Corp is synced: Shop Production.
    async fn sync(&mut self) {
        self.send(Command::AddIntegration {
            alias: "Example Corp".into(),
            start_url: "https://example.awsapps.com/start".into(),
            region: "eu-west-1".into(),
        });
        self.until(|s| s.sessions.iter().any(|(s, _)| s.alias == "Shop Production"))
            .await;
    }

    fn send(&self, command: Command) {
        self.said_nothing_in(&command);
        self.commands.send(command);
    }

    fn said_nothing_in(&self, command: &Command) {
        let shown = format!("{command:?}");
        assert!(!shown.contains("HIDDEN") && !shown.contains("123456"));
    }

    async fn create(&mut self, draft: Draft) -> SessionId {
        let keys = matches!(draft.access, Access::User { .. })
            .then(keys)
            .flatten();
        self.send(Command::CreateSession { draft, keys });
        self.saved().await
    }

    async fn saved(&mut self) -> SessionId {
        loop {
            match self.event().await {
                Event::Saved(id) => {
                    self.quiet(Duration::from_millis(10)).await;
                    return id;
                }
                Event::Changed(_) => {}
                other => panic!("{other:?}"),
            }
        }
    }

    /// A chained session with this alias.
    async fn chain(&mut self, alias: &str, assumer: &str) -> SessionId {
        let draft = chained(alias, self.session(assumer), "");
        self.create(draft).await
    }

    fn session(&self, alias: &str) -> &Session {
        let mut sessions = self.now.sessions.iter();
        &sessions.find(|(s, _)| s.alias == alias).expect(alias).0
    }

    fn id(&self, alias: &str) -> SessionId {
        self.session(alias).id()
    }

    fn is(&self, alias: &str) -> State {
        let id = self.id(alias);
        let mut sessions = self.now.sessions.iter();
        sessions.find(|(s, _)| s.id() == id).unwrap().1
    }

    fn start(&self, alias: &str) {
        self.send(Command::Start {
            session: self.id(alias),
            agreement: None,
        });
    }

    fn stop(&self, alias: &str) {
        self.send(Command::Stop(self.id(alias)));
    }

    async fn event(&mut self) -> Event {
        let event = tokio::time::timeout(48 * 60 * MINUTE, self.events.recv()).await;
        let event = event.expect("an event").expect("a service");
        self.hear(&event);
        event
    }

    fn hear(&mut self, event: &Event) {
        self.said += &format!("{event:?}\n");
        if let Event::Failed { error, .. } = event {
            self.said += &format!("{error}\n");
        }
        if let Event::Changed(snapshot) = event {
            self.now = snapshot.clone();
        }
    }

    /// Until the wanted state; every other event on the way is a failure of the test.
    async fn until(&mut self, wanted: impl Fn(&Snapshot) -> bool) {
        while !wanted(&self.now) {
            let event = self.event().await;
            let expected = matches!(
                event,
                Event::Changed(_) | Event::Saved(_) | Event::CodeAccepted(_)
            );
            assert!(expected, "{event:?}");
        }
    }

    async fn state(&mut self, alias: &str, state: State) {
        self.until(|s| {
            s.sessions
                .iter()
                .any(|(s, is)| s.alias == alias && *is == state)
        })
        .await;
    }

    /// The next event that is not a snapshot.
    async fn other(&mut self) -> Event {
        loop {
            match self.event().await {
                Event::Changed(_) | Event::Saved(_) | Event::CodeAccepted(_) => {}
                other => return other,
            }
        }
    }

    async fn failure(&mut self) -> (About, Error) {
        match self.other().await {
            Event::Failed { about, error } => (about, error),
            other => panic!("{other:?}"),
        }
    }

    /// Lets time pass; nothing but snapshots may come.
    async fn quiet(&mut self, time: Duration) {
        let end = tokio::time::Instant::now() + time;
        while let Ok(event) = tokio::time::timeout_at(end, self.events.recv()).await {
            let event = event.unwrap();
            self.hear(&event);
            let expected = matches!(
                event,
                Event::Changed(_) | Event::Saved(_) | Event::CodeAccepted(_)
            );
            assert!(expected, "{event:?}");
        }
    }

    /// Until the code of this user is asked for.
    async fn asked(&mut self, alias: &str) {
        let id = self.id(alias);
        self.until(|s| s.code.is_some_and(|c| c.session == id && !c.checking))
            .await;
    }

    fn type_code(&self, alias: &str, code: &str) {
        self.send(Command::ConfirmCode {
            session: self.id(alias),
            code: code.into(),
        });
    }

    /// The person types what the device shows.
    async fn right_code(&mut self, alias: &str) {
        self.asked(alias).await;
        self.sts.state().code = Some("123456");
        self.type_code(alias, "123456");
        self.until(|s| s.code.is_none()).await;
    }

    async fn test(&mut self, session: &str, draft: Draft) -> Result<Passed, Error> {
        let session = self.id(session);
        self.send(Command::TestSession {
            session,
            draft,
            keys: None,
        });
        self.tested().await
    }

    async fn tested(&mut self) -> Result<Passed, Error> {
        match self.other().await {
            Event::Tested { result, .. } => result,
            other => panic!("{other:?}"),
        }
    }

    fn credentials(&self) -> String {
        fs::read_to_string(&self.paths.credentials).unwrap_or_default()
    }

    fn workspace(&self) -> String {
        let path = self.folder.path().join("paguri/workspace.json");
        fs::read_to_string(path).unwrap_or_default()
    }

    /// In the keychain, for this session.
    fn entries(&self) -> usize {
        self.aws.keychain.len()
    }
}

// Story 2: an IAM User.

#[tokio::test(start_paused = true)]
async fn a_user_without_a_device_starts_and_renews_alone() {
    let mut app = App::new().await;
    let id = app.create(user("CI", "")).await;
    assert_eq!(app.entries(), 1);
    app.start("CI");
    app.state("CI", State::Active).await;
    assert!(
        app.credentials()
            .contains("[ci]\naws_access_key_id = ASIAEXAMPLE\n")
    );
    {
        let state = app.sts.state();
        assert_eq!(state.asked[0].signed_by.as_deref(), Some(ID));
        assert!(state.asked[0].url.contains("sts.eu-west-1."));
    }
    app.quiet(12 * 60 * MINUTE).await;
    assert_eq!(app.is("CI"), State::Active);
    assert_eq!(app.sts.asked_for("GetSessionToken"), 2);

    // Without new keys an active session goes on with a new alias, and starts again otherwise.
    let edit = |draft, keys| Command::EditSession {
        session: id,
        draft,
        keys,
    };
    let mut renamed = user("CI", "");
    renamed.alias = "CI User".into();
    app.send(edit(renamed.clone(), None));
    app.saved().await;
    assert_eq!(app.sts.asked_for("GetSessionToken"), 2);
    app.send(edit(
        renamed.clone(),
        Some(AccessKeys::new("AKIAHIDDENEXAMPLE2", "HIDDEN").unwrap()),
    ));
    app.saved().await;
    app.state("CI User", State::Active).await;
    let last = app.sts.state().asked.last().unwrap().signed_by.clone();
    assert_eq!(last.as_deref(), Some("AKIAHIDDENEXAMPLE2"));

    app.send(Command::DeleteSession(id));
    app.until(|s| s.sessions.is_empty()).await;
    assert_eq!(app.entries(), 0);
    assert!(!app.credentials().contains("[ci]"));
}

#[tokio::test(start_paused = true)]
async fn without_a_keychain_nothing_is_kept() {
    let mut app = App::new().await;
    let entries = app.aws.keychain.lock();
    let draft = user("CI", "");
    app.send(Command::CreateSession {
        draft: draft.clone(),
        keys: keys(),
    });
    assert_eq!(
        app.failure().await,
        (About::SessionForm, Error::KeychainUnavailable)
    );
    app.until(|s| s.sessions.is_empty()).await;

    app.aws.keychain.unlock(entries);
    let id = app.create(draft).await;
    let entries = app.aws.keychain.lock();
    let mut new = user("New", DEVICE);
    new.region = "us-east-1".into();
    app.send(Command::EditSession {
        session: id,
        draft: new,
        keys: keys(),
    });
    assert_eq!(app.failure().await.0, About::SessionForm);
    app.state("CI", State::Inactive).await;
    assert_eq!(app.session("CI").region, "eu-west-1");
    app.start("CI");
    assert_eq!(
        app.failure().await,
        (About::Session(id), Error::KeychainUnavailable)
    );
    app.send(Command::DeleteSession(id));
    assert_eq!(
        app.failure().await,
        (About::Session(id), Error::KeychainUnavailable)
    );
    assert_eq!(app.now.sessions.len(), 1, "or nobody could find its keys");

    // Somebody emptied the keychain.
    app.aws.keychain.unlock(Default::default());
    app.start("CI");
    assert_eq!(
        app.failure().await,
        (About::Session(id), Error::NoAccessKeys)
    );
    drop(entries);
}

#[tokio::test(start_paused = true)]
async fn only_a_user_has_keys_and_needs_them() {
    let mut app = App::new().await;
    for (draft, keys) in [(user("CI", ""), None), (federated("Platform"), keys())] {
        app.send(Command::CreateSession { draft, keys });
        assert_eq!(app.failure().await.0, About::SessionForm);
    }
    assert!(app.now.sessions.is_empty());
    assert_eq!(app.entries(), 0);
}

#[tokio::test(start_paused = true)]
async fn one_code_lasts_also_after_a_restart() {
    let mut app = App::with_user().await;
    app.start("CI");
    app.right_code("CI").await;
    app.state("CI", State::Active).await;
    for _ in 0..2 {
        app.stop("CI");
        app.state("CI", State::Inactive).await;
        app = app.restart().await;
        app.start("CI");
        app.state("CI", State::Active).await;
        assert!(app.now.code.is_none());
    }
    assert_eq!(app.sts.asked_for("GetSessionToken"), 1);

    // Another device: what the old one gave does not count.
    let session = app.id("CI");
    app.send(Command::EditSession {
        session,
        draft: user("CI", "GAHT87654321"),
        keys: None,
    });
    app.right_code("CI").await;
    app.state("CI", State::Active).await;
    // Nor with new access keys.
    app.send(Command::EditSession {
        session,
        draft: user("CI", "GAHT87654321"),
        keys: keys(),
    });
    app.right_code("CI").await;
    app.state("CI", State::Active).await;
}

#[tokio::test(start_paused = true)]
async fn a_wrong_code_is_asked_for_again() {
    let mut app = App::with_user().await;
    app.start("CI");
    app.asked("CI").await;
    assert_eq!(app.now.code.unwrap().refused, 0);
    for (wrong, refused) in [("654321", 1), ("12345", 2), ("12345a", 3), ("1234567", 4)] {
        app.type_code("CI", wrong);
        app.until(|s| s.code.is_some_and(|c| c.refused == refused && !c.checking))
            .await;
        assert_eq!(app.is("CI"), State::Pending);
    }
    assert_eq!(
        app.sts.asked_for("TokenCode"),
        1,
        "only six digits go to AWS"
    );
    app.right_code("CI").await;
    app.state("CI", State::Active).await;
}

#[tokio::test(start_paused = true)]
async fn cancel_ends_the_start() {
    let mut app = App::with_user().await;
    app.start("CI");
    app.asked("CI").await;
    app.send(Command::CancelCode);
    app.state("CI", State::Inactive).await;
    assert!(app.now.code.is_none());

    // While AWS is asked, too.
    app.start("CI");
    app.asked("CI").await;
    app.type_code("CI", "654321");
    app.until(|s| s.code.is_some_and(|c| c.checking)).await;
    app.send(Command::CancelCode);
    app.state("CI", State::Inactive).await;
    app.quiet(MINUTE).await;
    assert!(app.now.code.is_none());
}

#[tokio::test(start_paused = true)]
async fn what_waits_shares_a_code_and_two_users_take_turns() {
    let mut app = App::with_user().await;
    app.create(user("Other", DEVICE)).await;
    app.chain("Billing", "CI").await;
    app.start("CI");
    app.asked("CI").await;
    app.start("Other");
    app.start("Billing");
    app.quiet(SECOND).await;
    assert_eq!(app.now.code.unwrap().session, app.id("CI"));
    app.sts.state().code = Some("123456");
    app.type_code("CI", "123456");
    app.asked("Other").await;
    app.state("CI", State::Active).await;
    app.state("Billing", State::Active).await;
    assert_eq!(app.is("Other"), State::Pending);
    app.right_code("Other").await;
    app.state("Other", State::Active).await;
    assert_eq!(app.sts.asked_for("TokenCode"), 2);
}

#[tokio::test(start_paused = true)]
async fn a_failure_with_the_code_ends_the_start() {
    let mut app = App::with_user().await;
    app.start("CI");
    app.asked("CI").await;
    app.sts.state().refuses = Some(("GetSessionToken", "InvalidClientTokenId"));
    app.type_code("CI", "123456");
    let about = About::Session(app.id("CI"));
    assert_eq!(app.failure().await, (about, AwsError::KeysRefused.into()));
    app.state("CI", State::Inactive).await;

    // The keychain does not take what the code gave.
    app.sts.state().refuses = None;
    app.start("CI");
    app.asked("CI").await;
    app.sts.state().code = Some("123456");
    app.type_code("CI", "123456");
    app.until(|s| s.code.is_some_and(|c| c.checking)).await;
    app.quiet(Duration::from_millis(100)).await;
    app.aws.keychain.lock();
    assert_eq!(app.failure().await, (about, Error::KeychainUnavailable));
    app.state("CI", State::Inactive).await;
}

#[tokio::test(start_paused = true)]
async fn a_renewal_asks_only_when_the_person_wants_it() {
    let mut app = App::with_user().await;
    app.chain("Billing", "CI").await;
    app.start("CI");
    app.right_code("CI").await;
    app.start("Billing");
    app.state("Billing", State::Active).await;
    let Event::CodeNeeded {
        session, sessions, ..
    } = app.other().await
    else {
        panic!()
    };
    assert_eq!(session, app.id("CI"));
    assert_eq!(sessions.len(), 2);
    app.quiet(MINUTE).await;
    assert!(app.now.code.is_none(), "no dialog by itself");
    assert!(app.now.needs_login && app.now.stopped.is_empty());
    app.send(Command::EnterCode(session));
    app.right_code("CI").await;
    app.quiet(60 * MINUTE).await;
    assert_eq!(app.is("CI"), State::Active);
    assert_eq!(app.is("Billing"), State::Active);
    assert!(!app.now.needs_login);

    // Said again for the next one. This time nobody comes.
    let Event::CodeNeeded { .. } = app.other().await else {
        panic!()
    };
    let mut ended = 0;
    while ended < 2 {
        let (_, error) = app.failure().await;
        assert_eq!(error, Error::KeysEnded);
        ended += 1;
    }
    app.quiet(60 * MINUTE).await;
    assert_eq!(app.is("CI"), State::Inactive);
    assert_eq!(app.now.stopped, [app.id("CI"), app.id("Billing")]);
    assert!(app.now.needs_login);
    app.send(Command::EnterCode(session));
    app.right_code("CI").await;
    app.start("CI");
    app.state("CI", State::Active).await;
    assert_eq!(app.now.stopped, [app.id("Billing")]);
    assert!(!app.now.needs_login);
    app.send(Command::DeleteSession(app.id("Billing")));
    app.until(|s| s.stopped.is_empty()).await;
}

#[tokio::test(start_paused = true)]
async fn a_sleep_past_the_end_stops_the_user() {
    let mut app = App::with_user().await;
    app.start("CI");
    app.right_code("CI").await;
    app.state("CI", State::Active).await;
    app.aws.clock.sleep(20 * 60 * MINUTE);
    assert!(matches!(app.other().await, Event::CodeNeeded { .. }));
    assert_eq!(app.failure().await.1, Error::KeysEnded);
    app.state("CI", State::Inactive).await;
}

// Story 1: a chained role.

#[tokio::test(start_paused = true)]
async fn a_role_starts_from_each_kind_of_session() {
    let mut app = App::with_user().await;
    app.sync().await;
    app.create(federated("Platform")).await;
    app.company.page().logged_in = true;
    for (alias, assumer) in [
        ("One", "Shop Production"),
        ("Two", "Platform"),
        ("Three", "CI"),
    ] {
        app.chain(alias, assumer).await;
        app.start(alias);
        match assumer {
            "Platform" => {
                app.until(|s| s.window.is_some()).await;
                app.send(Command::ContinueLogIn);
            }
            "CI" => app.right_code("CI").await,
            _ => {}
        }
        app.state(alias, State::Active).await;
        assert_eq!(app.is(assumer), State::Inactive);
        let request = app.sts.state().asked.last().unwrap().clone();
        assert!(request.body.contains("role%2FAudit"));
        assert!(request.body.contains("RoleSessionName=paguri-Ada-L"));
        assert_eq!(request.signed_by.as_deref(), Some("ASIAEXAMPLE"));
        let profile = format!("[{}]", alias.to_lowercase());
        assert!(app.credentials().contains(&profile));
    }
    assert_eq!(app.credentials().matches("aws_session_token").count(), 3);

    // The assumer may be active as well, and a name of one's own is used.
    app.start("CI");
    app.state("CI", State::Active).await;
    let named = chained("Named", app.session("CI"), "ada@example");
    app.create(named).await;
    app.start("Named");
    app.state("Named", State::Active).await;
    assert_eq!(app.is("CI"), State::Active);
    assert_eq!(app.sts.asked_for("RoleSessionName=ada%40example"), 1);
    app.quiet(5 * 60 * MINUTE).await;
    for alias in ["One", "Two", "Three", "Named", "CI"] {
        assert_eq!(app.is(alias), State::Active, "{alias} is renewed");
    }
}

#[tokio::test(start_paused = true)]
async fn a_logout_stops_a_chain_and_a_start_logs_in() {
    let mut app = App::new().await;
    app.sync().await;
    let chain = app.chain("Billing", "Shop Production").await;
    app.start("Billing");
    app.state("Billing", State::Active).await;
    let integration = app.now.integrations[0].0.id();
    app.send(Command::LogOut(integration));
    app.state("Billing", State::Inactive).await;
    app.until(|s| s.sessions.len() == 1).await;
    app.quiet(SECOND).await;

    // The assumer is not in the list, and the login comes first.
    app.start("Billing");
    app.until(|s| s.login.is_some()).await;
    app.state("Billing", State::Active).await;
    app.until(|s| s.sessions.len() == 2).await;
    assert_eq!(app.id("Billing"), chain);

    // The end of the login concerns a chain too.
    let Event::LoginEnds { active, .. } = app.other().await else {
        panic!()
    };
    assert_eq!(active, 1);
}

#[tokio::test(start_paused = true)]
async fn the_end_of_a_login_stops_a_chain() {
    let mut app = App::new().await;
    app.sync().await;
    let chain = app.chain("Billing", "Shop Production").await;
    app.start("Billing");
    app.state("Billing", State::Active).await;
    app.aws.change(|b| b.revoked = 1);
    match app.other().await {
        Event::LoginEnded { stopped, .. } => assert_eq!(stopped, [chain]),
        other => panic!("{other:?}"),
    }
    app.until(|s| s.needs_login && s.stopped == [chain]).await;
}

#[tokio::test(start_paused = true)]
async fn a_company_ends_and_begins_a_chain() {
    let mut app = App::new().await;
    app.create(federated("Platform")).await;
    let chain = app.chain("Billing", "Platform").await;
    app.start("Billing");
    app.until(|s| s.window.is_some()).await;
    app.company.page().logged_in = true;
    app.send(Command::ContinueLogIn);
    app.state("Billing", State::Active).await;
    assert_eq!(app.is("Platform"), State::Inactive);

    app.company.page().logged_in = false;
    let Event::LoginNeeded {
        address, sessions, ..
    } = app.other().await
    else {
        panic!()
    };
    assert_eq!(sessions, [chain]);
    app.company.page().logged_in = true;
    app.send(Command::LogInToAddress(address));
    app.until(|s| s.window.is_some()).await;
    app.send(Command::ContinueLogIn);
    app.quiet(60 * MINUTE).await;
    assert_eq!(app.is("Billing"), State::Active);
    app.send(Command::LogOutOfAddress(address));
    app.state("Billing", State::Inactive).await;
}

#[tokio::test(start_paused = true)]
async fn a_refusal_says_whose_it_is() {
    let mut app = App::new().await;
    app.sync().await;
    app.create(federated("Platform")).await;
    let billing = About::Session(app.chain("Billing", "Shop Production").await);
    let audit = About::Session(app.chain("Audit", "Platform").await);
    app.sts.state().refuses = Some(("AssumeRole", "AccessDenied"));
    app.start("Billing");
    assert_eq!(app.failure().await, (billing, AwsError::RoleRefused.into()));

    app.company.page().logged_in = true;
    app.company.page().roles = Some(vec![role("Other")]);
    app.start("Audit");
    app.until(|s| s.window.is_some()).await;
    app.send(Command::ContinueLogIn);
    assert_eq!(app.failure().await, (audit, Error::AssumerLacksRole));
    app.company.page().roles = None;
    app.company.page().refuses = Some("AccessDenied");
    app.start("Audit");
    assert_eq!(app.failure().await, (audit, Error::AssumerRefused));

    // A sync that removes the assumer leaves the session.
    app.aws.change(|b| b.roles.clear());
    let integration = app.now.integrations[0].0.id();
    app.send(Command::Sync(integration));
    assert_eq!(app.other().await, Event::NoRoles(integration));
    app.quiet(SECOND).await;
    assert_eq!(app.now.sessions.len(), 3);
}

// Story 3: test, edit, delete.

#[tokio::test(start_paused = true)]
async fn a_test_changes_nothing_and_asks_for_nothing() {
    let mut app = App::with_user().await;
    app.sync().await;
    app.create(user("Plain", "")).await;
    app.create(federated("Platform")).await;
    app.chain("Billing", "Shop Production").await;
    app.chain("Audit", "Platform").await;
    app.chain("Night", "CI").await;
    let before = (app.workspace(), app.credentials(), app.now.clone());
    let from = |app: &App, assumer: &str| chained("Edited", app.session(assumer), "");

    assert_eq!(
        app.test("Plain", user("Plain", "")).await,
        Ok(Passed::Whole)
    );
    assert_eq!(
        app.test("CI", user("CI", DEVICE)).await,
        Ok(Passed::WithoutCode)
    );
    let draft = from(&app, "Shop Production");
    assert_eq!(app.test("Billing", draft.clone()).await, Ok(Passed::Whole));
    assert_eq!(app.sts.asked_for("TokenCode"), 0);

    // What only the person can give is said.
    assert_eq!(
        app.test("Night", from(&app, "CI")).await,
        Err(Error::CodeNeeded)
    );
    for (session, draft) in [
        ("Platform", federated("Platform")),
        ("Audit", from(&app, "Platform")),
    ] {
        let error = app.test(session, draft).await.unwrap_err();
        assert_eq!(error.kind(), Kind::NotSignedIn);
    }
    app.quiet(MINUTE).await;
    let browsers = {
        let page = app.company.page();
        page.windows + page.silent
    };
    assert_eq!(browsers, 0);

    app.sts.state().refuses = Some(("AssumeRole", "AccessDenied"));
    let error = app.test("Billing", draft.clone()).await.unwrap_err();
    assert_eq!(error, AwsError::RoleRefused.into());
    app.sts.state().refuses = None;
    // Another access method, and keys for a session without.
    assert!(app.test("Billing", user("CI", "")).await.is_err());
    let session = app.id("Billing");
    let test = |keys| Command::TestSession {
        session,
        draft: draft.clone(),
        keys,
    };
    app.send(test(keys()));
    assert!(app.tested().await.is_err());

    // A newer test takes the place of the older one; a form that closes ends it.
    app.send(test(None));
    app.send(test(None));
    assert_eq!(app.tested().await, Ok(Passed::Whole));
    app.quiet(MINUTE).await;
    app.send(test(None));
    app.send(Command::CancelTest);
    app.quiet(MINUTE).await;

    // Keys that were typed are tried in place of those that are kept.
    app.send(Command::TestSession {
        session: app.id("Plain"),
        draft: user("Plain", ""),
        keys: Some(AccessKeys::new("AKIAHIDDENEXAMPLE2", "HIDDEN").unwrap()),
    });
    assert_eq!(app.tested().await, Ok(Passed::Whole));
    let last = app.sts.state().asked.last().unwrap().signed_by.clone();
    assert_eq!(last.as_deref(), Some("AKIAHIDDENEXAMPLE2"));
    assert_eq!(
        before,
        (app.workspace(), app.credentials(), app.now.clone())
    );

    // With a login a federated one is tried without a window.
    app.start("Platform");
    app.until(|s| s.window.is_some()).await;
    app.company.page().logged_in = true;
    app.send(Command::ContinueLogIn);
    app.state("Platform", State::Active).await;
    assert_eq!(
        app.test("Platform", federated("Platform")).await,
        Ok(Passed::Whole)
    );
    app.company.page().roles = Some(vec![role("Other")]);
    let error = app.test("Platform", federated("Platform")).await;
    assert!(matches!(error, Err(Error::OtherRoles(_))));
    assert_eq!(app.is("Platform"), State::Active);
    assert_eq!(app.company.page().windows, 1);
}

#[tokio::test(start_paused = true)]
async fn an_assumer_takes_its_chain_along() {
    let mut app = App::with_user().await;
    app.sync().await;
    app.chain("Billing", "CI").await;
    app.chain("Audit", "Shop Production").await;
    app.start("Billing");
    app.right_code("CI").await;
    app.state("Billing", State::Active).await;
    app.start("Audit");
    app.state("Audit", State::Active).await;
    app.send(Command::DeleteSession(app.id("CI")));
    app.until(|s| s.sessions.len() == 2).await;
    assert!(!app.credentials().contains("[billing]"));
    assert_eq!(app.entries(), 1, "the login of the integration");

    app.send(Command::DeleteIntegration(app.now.integrations[0].0.id()));
    app.until(|s| s.integrations.is_empty()).await;
    app.quiet(SECOND).await;
    assert!(app.now.sessions.is_empty());
    assert!(!app.credentials().contains("[audit]"));
    assert_eq!(app.entries(), 0);
}

#[tokio::test(start_paused = true)]
async fn an_edited_session_starts_again_once() {
    let mut app = App::new().await;
    app.create(user("CI", "")).await;
    app.sync().await;
    let id = app.chain("Billing", "CI").await;
    let mut pinned = app.session("Billing").clone();
    pinned.pinned = true;
    app.send(Command::ChangeSession(pinned));
    app.start("Billing");
    app.state("Billing", State::Active).await;
    let assumed = |app: &App| app.sts.asked_for("Action=AssumeRole&");
    let edit = |session, draft| Command::EditSession {
        session,
        draft,
        keys: None,
    };

    let mut draft = chained("Billing", app.session("CI"), "");
    draft.alias = "Accounts".into();
    app.send(edit(id, draft.clone()));
    app.state("Accounts", State::Active).await;
    app.quiet(MINUTE).await;
    assert_eq!(assumed(&app), 1, "only the alias");

    draft.region = "us-east-1".into();
    app.send(edit(id, draft));
    app.state("Accounts", State::Pending).await;
    app.state("Accounts", State::Active).await;
    let from_shop = chained("Accounts", app.session("Shop Production"), "");
    app.send(edit(id, from_shop));
    app.state("Accounts", State::Pending).await;
    app.state("Accounts", State::Active).await;
    app.quiet(MINUTE).await;
    assert_eq!(assumed(&app), 3);
    assert_eq!(
        (app.id("Accounts"), app.session("Accounts").pinned),
        (id, true)
    );

    // The assumer is edited: what runs goes on.
    let session = app.id("CI");
    app.send(edit(session, user("CI", DEVICE)));
    app.quiet(MINUTE).await;
    assert_eq!(app.is("Accounts"), State::Active);
    assert_eq!(assumed(&app), 3);
}

#[tokio::test(start_paused = true)]
async fn no_secret_comes_out() {
    let mut app = App::with_user().await;
    app.chain("Billing", "CI").await;
    app.start("CI");
    app.asked("CI").await;
    app.type_code("CI", "654321");
    app.until(|s| s.code.is_some_and(|c| c.refused == 1 && !c.checking))
        .await;
    app.right_code("CI").await;
    app.start("Billing");
    app.state("Billing", State::Active).await;
    app.state("CI", State::Active).await;
    for (call, code) in [
        ("GetSessionToken", "SignatureDoesNotMatch"),
        ("GetSessionToken", "AccessDenied"),
        ("AssumeRole", "AccessDenied"),
        ("AssumeRole", "Odd"),
    ] {
        app.sts.state().refuses = Some((call, code));
        let draft = chained("Billing", app.session("CI"), "");
        let _ = app.test("Billing", draft).await;
        let _ = app.test("CI", user("CI", DEVICE)).await;
    }
    app.stop("Billing");
    app.start("Billing");
    app.failure().await;
    app.sts.state().refuses = None;
    app.other().await;

    // Temporary keys are in the credentials file, and only there.
    let credentials = app.credentials();
    assert!(credentials.contains("[ci]") && !credentials.contains(ID));
    assert!(!credentials.contains("HIDDEN-s"));
    let elsewhere = app.said.clone() + &app.workspace();
    for secret in ["HIDDEN", "ASIA", "123456", "654321"] {
        assert!(!elsewhere.contains(secret), "{secret}");
    }
}

// 010: the web console.

impl App {
    fn console(&self, alias: &str, purpose: Purpose) {
        self.send(Command::Console {
            session: self.id(alias),
            purpose,
        });
    }

    /// Which session, and what for. The address is a whole one.
    async fn address(&mut self) -> (SessionId, Purpose) {
        match self.other().await {
            Event::Console {
                session,
                purpose,
                address,
            } => {
                assert!(address.expose().ends_with("&SigninToken=HIDDEN-console"));
                assert!(!self.said.contains("HIDDEN"), "{}", self.said);
                (session, purpose)
            }
            other => panic!("{other:?}"),
        }
    }

    /// The lengths that were asked for, in hours.
    fn lengths(&self) -> Vec<Option<u32>> {
        let state = self.sts.state();
        let consoles = state
            .asked
            .iter()
            .filter(|r| r.body.contains("getSigninToken"));
        let length = |body: &str| {
            let (_, rest) = body.split_once("SessionDuration=")?;
            let seconds: u32 = rest.split('&').next()?.parse().ok()?;
            Some(seconds / 3600)
        };
        consoles.map(|r| length(&r.body)).collect()
    }
}

#[tokio::test(start_paused = true)]
async fn a_console_opens_and_the_session_stays_as_it_is() {
    let mut app = App::new().await;
    app.sync().await;
    app.send(Command::SetConsoleHours(12));
    app.chain("Audit", "Shop Production").await;
    let (shop, audit) = (app.id("Shop Production"), app.id("Audit"));
    let keys = |app: &App| app.aws.asked_for("/federation/credentials");
    assert_eq!(keys(&app), 0);

    app.console("Shop Production", Purpose::Open);
    app.until(|s| s.opening == [shop]).await;
    assert_eq!(app.address().await, (shop, Purpose::Open));
    app.until(|s| s.opening.is_empty()).await;
    app.console("Audit", Purpose::Copy);
    assert_eq!(app.address().await, (audit, Purpose::Copy));
    assert_eq!(
        app.lengths(),
        [Some(12), None],
        "a chained one has no length"
    );
    assert_eq!(app.is("Shop Production"), State::Inactive);
    assert_eq!(app.is("Audit"), State::Inactive);
    assert_eq!((keys(&app), app.credentials()), (2, String::new()));

    // An active one has keys already; those that end soon are not used.
    app.start("Shop Production");
    app.state("Shop Production", State::Active).await;
    app.console("Shop Production", Purpose::Open);
    app.address().await;
    assert_eq!(keys(&app), 3);
    app.quiet(40 * MINUTE).await;
    app.console("Shop Production", Purpose::Open);
    app.address().await;
    assert_eq!(keys(&app), 4);
    assert_eq!(app.is("Shop Production"), State::Active);
    app.quiet(MINUTE).await;
}

#[tokio::test(start_paused = true)]
async fn a_second_wish_changes_what_the_console_is_for() {
    let mut app = App::new().await;
    app.sync().await;
    app.console("Shop Production", Purpose::Open);
    app.console("Shop Production", Purpose::Copy);
    assert_eq!(app.address().await.1, Purpose::Copy);
    app.quiet(MINUTE).await;
    assert_eq!(app.lengths(), [Some(1)], "asked once");
}

#[tokio::test(start_paused = true)]
async fn a_console_that_is_refused_says_so() {
    let mut app = App::with_user().await;
    let user = app.id("CI");
    app.console("CI", Purpose::Open);
    let (about, error) = app.failure().await;
    assert_eq!(
        (about, error.kind()),
        (About::Console(user), Kind::WrongInput)
    );

    app.sync().await;
    let shop = app.id("Shop Production");
    app.sts.state().console = false;
    app.console("Shop Production", Purpose::Open);
    let refused = Error::Aws(AwsError::ConsoleRefused);
    assert_eq!(app.failure().await, (About::Console(shop), refused));
    assert_eq!(app.lengths(), [Some(1), None], "also without a length");
    app.until(|s| s.opening.is_empty()).await;
    assert!(!app.said.contains("HIDDEN"));
}

#[tokio::test(start_paused = true)]
async fn a_console_waits_for_the_login_of_aws() {
    let mut app = App::new().await;
    app.sync().await;
    let shop = app.id("Shop Production");
    // The token does not work any more, and nobody was told.
    app.aws.change(|aws| {
        aws.revoked = 1;
        aws.person = common::Person::Waits;
    });
    app.console("Shop Production", Purpose::Open);
    app.until(|s| s.login.is_some()).await;
    app.send(Command::CancelLogIn);
    app.until(|s| s.opening.is_empty() && s.login.is_none())
        .await;
    app.quiet(MINUTE).await;

    app.console("Shop Production", Purpose::Open);
    app.until(|s| s.login.is_some()).await;
    app.aws.change(|aws| aws.person = common::Person::Allows);
    assert_eq!(app.address().await, (shop, Purpose::Open));
    assert_eq!(app.is("Shop Production"), State::Inactive);
}

#[tokio::test(start_paused = true)]
async fn a_console_waits_for_the_page_of_a_company() {
    let mut app = App::new().await;
    let platform = app.create(federated("Platform")).await;
    app.console("Platform", Purpose::Open);
    app.until(|s| s.window.is_some()).await;
    app.company.page().logged_in = true;
    app.send(Command::ContinueLogIn);
    assert_eq!(app.address().await, (platform, Purpose::Open));
    assert_eq!(
        app.company.page().silent,
        1,
        "with the response of the login"
    );

    // Logged in, without a window.
    app.console("Platform", Purpose::Open);
    app.address().await;
    let counted = {
        let page = app.company.page();
        (page.windows, page.silent)
    };
    assert_eq!(counted, (1, 2));

    // The company wants the person after all; whoever logs out wants no console.
    app.company.page().logged_in = false;
    app.console("Platform", Purpose::Open);
    app.until(|s| s.window.is_some()).await;
    let address = app.now.addresses[0].0.id();
    app.send(Command::LogOutOfAddress(address));
    app.until(|s| s.window.is_none() && s.opening.is_empty())
        .await;
    app.quiet(MINUTE).await;

    // Another role would start the session.
    app.company.page().roles = Some(vec![role("ReadOnly")]);
    app.console("Platform", Purpose::Open);
    app.until(|s| s.window.is_some()).await;
    app.company.page().logged_in = true;
    app.send(Command::ContinueLogIn);
    let (about, error) = app.failure().await;
    assert_eq!(about, About::Console(platform));
    assert!(matches!(error, Error::OtherRoles(_)));
}

#[tokio::test(start_paused = true)]
async fn a_console_waits_for_a_code_and_goes_with_its_session() {
    let mut app = App::with_user().await;
    let night = app.chain("Night", "CI").await;
    app.console("Night", Purpose::Open);
    app.right_code("CI").await;
    assert_eq!(app.address().await, (night, Purpose::Open));

    app.console("Night", Purpose::Open);
    app.until(|s| s.opening == [night]).await;
    app.send(Command::DeleteSession(night));
    app.until(|s| s.opening.is_empty()).await;
    app.quiet(MINUTE).await;
}

#[tokio::test(start_paused = true)]
async fn segments_are_saved_and_deleted() {
    let mut app = App::new().await;
    let mut filter = paguri_core::list::Filter::default();
    filter.regions.insert("eu-west-1".into());
    let save = |name: &str, filter: &paguri_core::list::Filter| Command::SaveSegment {
        name: name.into(),
        filter: filter.clone(),
    };
    app.send(save("Ireland", &filter));
    app.until(|s| s.segments.len() == 1).await;
    assert_eq!(app.now.segments[0].filter, filter);
    app.send(save(" ", &filter));
    assert_eq!(app.failure().await.0, About::Nothing);
    app.send(Command::SetConsoleHours(13));
    assert_eq!(app.failure().await.0, About::Nothing);
    let mut app = app.restart().await;
    assert_eq!(app.now.segments.len(), 1);
    app.send(Command::DeleteSegment("Ireland".into()));
    app.until(|s| s.segments.is_empty()).await;
}
