//! The user stories of 002, with a source of keys that the test answers and a clock it can move.

mod common;

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use paguri_core::aws_files::Paths;
use paguri_core::keys::Keys;
use paguri_core::profile::ProfileName;
use paguri_core::session::{Session, SessionId, SessionKind, State};
use paguri_core::workspace::Method;
use paguri_service::{
    Command, Commands, Config, Error, Event, HandedOut, Service, Snapshot, prepare,
};
use secrecy::ExposeSecret as _;
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;

const HOUR: Duration = Duration::from_secs(3600);
const MINUTE: Duration = Duration::from_secs(60);
const SECOND: Duration = Duration::from_secs(1);

type Reply = oneshot::Sender<Result<Keys, Error>>;

struct App {
    folder: tempfile::TempDir,
    paths: Paths,
    commands: Commands,
    events: mpsc::UnboundedReceiver<Event>,
    requests: mpsc::UnboundedReceiver<(Session, Reply)>,
    /// How far the clock is ahead of Tokio's: a computer that slept.
    slept: Arc<Mutex<Duration>>,
    start: (SystemTime, Instant),
    runner: tokio::task::JoinHandle<()>,
}

fn name(name: &str) -> ProfileName {
    ProfileName::new(name).unwrap()
}

fn network() -> Error {
    paguri_aws::Error::NoNetwork.into()
}

fn busy() -> Error {
    paguri_aws::Error::SlowedDown.into()
}

fn refused() -> Error {
    paguri_aws::Error::AccessDenied.into()
}

impl App {
    fn new() -> Self {
        Self::with("", "")
    }

    fn with(credentials: &str, config: &str) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let paths = Paths::new(None, None, folder.path());
        fs::create_dir(folder.path().join(".aws")).unwrap();
        fs::write(&paths.credentials, credentials).unwrap();
        fs::write(&paths.config, config).unwrap();
        Self::open(folder)
    }

    fn open(folder: tempfile::TempDir) -> Self {
        Self::run_by(folder, std::env::current_exe().unwrap())
    }

    fn run_by(folder: tempfile::TempDir, program: PathBuf) -> Self {
        let paths = Paths::new(None, None, folder.path());
        let slept = Arc::new(Mutex::new(Duration::ZERO));
        let start = (SystemTime::now(), Instant::now());
        let (asked, requests) = mpsc::unbounded_channel();
        let ahead = slept.clone();
        let config = Config {
            folder: folder.path().join("paguri"),
            paths: paths.clone(),
            program,
            source: Arc::new(move |_, session| {
                let (reply, answer) = oneshot::channel();
                asked.send((session, reply)).unwrap();
                Box::pin(async move { answer.await.unwrap_or(Err(network())) })
            }),
            sso: common::Aws::new(0, false).sso(),
            saml: common::saml(),
            iam: common::iam(),
            updates: None,
            now: Arc::new(move || start.0 + start.1.elapsed() + *ahead.lock().unwrap()),
        };
        let (commands, runner) = prepare(config).unwrap();
        let events = commands.listen();
        Self {
            folder,
            paths,
            commands,
            events,
            requests,
            slept,
            start,
            runner: tokio::spawn(runner.run()),
        }
    }

    fn now(&self) -> SystemTime {
        self.start.0 + self.start.1.elapsed() + *self.slept.lock().unwrap()
    }

    fn sleep(&self, time: Duration) {
        *self.slept.lock().unwrap() += time;
    }

    fn keys(&self, n: u32, life: Duration) -> Keys {
        let value = |name: &str| format!("{name}{n}").into();
        let ends_at = self.now() + life;
        Keys::new(value("ASIA"), value("s"), value("t"), ends_at).unwrap()
    }

    fn credentials(&self) -> String {
        fs::read_to_string(&self.paths.credentials).unwrap_or_default()
    }

    fn config(&self) -> String {
        fs::read_to_string(&self.paths.config).unwrap_or_default()
    }

    /// As `paguri session generate` asks.
    fn ask(&self, number: u64) -> mpsc::UnboundedReceiver<HandedOut> {
        let (answer, answers) = mpsc::unbounded_channel();
        self.send(Command::HandOut {
            session: number,
            answer,
        });
        answers
    }

    /// The access key, or why there is none.
    async fn handed_out(&self, session: SessionId) -> Result<String, String> {
        key(self.ask(session.number())).await
    }

    fn send(&self, command: Command) {
        self.commands.send(command);
    }

    fn start(&self, session: SessionId) {
        self.send(Command::Start {
            session,
            agreement: None,
        });
    }

    async fn event(&mut self) -> Event {
        let event = tokio::time::timeout(24 * HOUR, self.events.recv()).await;
        event.expect("an event").expect("a service")
    }

    /// Skips what comes before.
    async fn snapshot(&mut self, wanted: impl Fn(&Snapshot) -> bool) -> Snapshot {
        loop {
            match self.event().await {
                Event::Changed(snapshot) if wanted(&snapshot) => return snapshot,
                _ => {}
            }
        }
    }

    async fn state(&mut self, session: SessionId, state: State) {
        let is = |s: &Snapshot| {
            s.sessions
                .iter()
                .any(|(s, now)| s.id() == session && *now == state)
        };
        self.snapshot(is).await;
    }

    async fn failure(&mut self) -> Error {
        loop {
            if let Event::Failed { error, .. } = self.event().await {
                return error;
            }
        }
    }

    async fn request(&mut self) -> (Session, Reply) {
        let request = tokio::time::timeout(24 * HOUR, self.requests.recv()).await;
        request.expect("a request").expect("a service")
    }

    /// Lets the service handle everything that was sent, without time passing for the clock.
    async fn settle(&mut self) -> Snapshot {
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
        let mut events = self.commands.listen();
        match events.recv().await {
            Some(Event::Changed(snapshot)) => snapshot,
            other => panic!("{other:?}"),
        }
    }

    async fn add(&mut self, alias: &str, profile: &str) -> SessionId {
        if profile != "default" {
            self.send(Command::AddProfile(name(profile)));
        }
        self.send(Command::AddSession {
            alias: alias.into(),
            kind: SessionKind::IamUser { mfa_device: None },
            profile: name(profile),
            region: "eu-west-1".into(),
        });
        let sessions = self.settle().await.sessions;
        sessions.last().unwrap().0.id()
    }

    async fn activate(&mut self, session: SessionId, n: u32) {
        self.start(session);
        let (_, reply) = self.request().await;
        reply.send(Ok(self.keys(n, HOUR))).unwrap();
        self.state(session, State::Active).await;
    }
}

async fn key(mut answers: mpsc::UnboundedReceiver<HandedOut>) -> Result<String, String> {
    let keys = answers.recv().await.expect("an answer")?;
    let keys: serde_json::Value = serde_json::from_str(keys.expose_secret()).unwrap();
    Ok(keys["AccessKeyId"].as_str().unwrap().into())
}

// Story 1

#[tokio::test(start_paused = true)]
async fn keys_go_in_and_come_out() {
    let mut app = App::with("# mine\n[q]\na = b", "[default]\nregion = x\n");
    let session = app.add("Example Corp", "p").await;
    app.start(session);
    app.state(session, State::Pending).await;
    assert!(!app.credentials().contains("[p]"));
    let (asked, reply) = app.request().await;
    assert_eq!(asked.id(), session);
    reply.send(Ok(app.keys(1, HOUR))).unwrap();
    app.state(session, State::Active).await;
    assert!(
        app.credentials()
            .contains("[p]\naws_access_key_id = ASIA1\n")
    );
    app.send(Command::Stop(session));
    app.state(session, State::Inactive).await;
    assert_eq!(app.credentials(), "# mine\n[q]\na = b");
}

#[tokio::test(start_paused = true)]
async fn a_failed_start_is_not_tried_again() {
    let mut app = App::new();
    let session = app.add("a", "p").await;
    app.start(session);
    app.request().await.1.send(Err(network())).unwrap();
    assert_eq!(app.failure().await, network());
    app.state(session, State::Inactive).await;
    tokio::time::sleep(HOUR).await;
    assert!(app.requests.try_recv().is_err());
    assert_eq!(app.credentials(), "");
}

#[tokio::test(start_paused = true)]
async fn renews_ten_minutes_before_the_end() {
    let mut app = App::new();
    let session = app.add("a", "p").await;
    app.activate(session, 1).await;
    let before = app.now();
    let (_, reply) = app.request().await;
    let waited = app.now().duration_since(before).unwrap();
    assert!((50 * MINUTE..51 * MINUTE).contains(&waited), "{waited:?}");
    reply.send(Ok(app.keys(2, HOUR))).unwrap();
    app.settle().await;
    assert!(app.credentials().contains("ASIA2"));
    // And again.
    app.request().await;
}

#[tokio::test(start_paused = true)]
async fn renews_within_ten_seconds_after_the_computer_slept() {
    let mut app = App::new();
    let session = app.add("a", "p").await;
    app.activate(session, 1).await;
    app.sleep(8 * HOUR);
    let woke = Instant::now();
    let (_, reply) = app.request().await;
    assert!(woke.elapsed() <= Duration::from_secs(10));
    reply.send(Ok(app.keys(2, HOUR))).unwrap();
    app.settle().await;
    assert!(app.credentials().contains("ASIA2"));
}

#[tokio::test(start_paused = true)]
async fn tries_again_with_growing_pauses_until_the_keys_end() {
    let mut app = App::new();
    let session = app.add("a", "p").await;
    app.activate(session, 1).await;
    let mut asked = Vec::new();
    loop {
        tokio::select! {
            Some((_, reply)) = app.requests.recv() => {
                asked.push(Instant::now());
                reply.send(Err(busy())).unwrap();
            }
            event = app.events.recv() => match event.unwrap() {
                Event::Failed { error: Error::KeysEnded, .. } => break,
                Event::Failed { error, .. } => assert_eq!(asked.len(), 1, "{error}"),
                _ => {}
            },
        }
    }
    let pauses: Vec<_> = asked.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(pauses.len() >= 5, "{pauses:?}");
    assert!(pauses.is_sorted(), "{pauses:?}");
    assert!(app.settle().await.sessions[0].1 == State::Inactive);
    assert_eq!(app.credentials(), "");
}

#[tokio::test(start_paused = true)]
async fn the_network_may_come_back() {
    let mut app = App::new();
    let session = app.add("a", "p").await;
    app.activate(session, 1).await;
    app.request().await.1.send(Err(network())).unwrap();
    let (_, reply) = app.request().await;
    reply.send(Ok(app.keys(2, HOUR))).unwrap();
    let snapshot = app.settle().await;
    assert_eq!(snapshot.sessions[0].1, State::Active);
    assert!(app.credentials().contains("ASIA2"));
}

/// Of story 3 of 008: what is not a snapshot, while every try gets this answer.
async fn answer_all(app: &mut App, time: Duration, answer: impl Fn() -> Error) -> Vec<Event> {
    let end = Instant::now() + time;
    let mut heard = Vec::new();
    loop {
        tokio::select! {
            Some((_, reply)) = app.requests.recv() => {
                let _ = reply.send(Err(answer()));
            }
            event = app.events.recv() => match event.unwrap() {
                Event::Changed(_) => {}
                other => heard.push(other),
            },
            () = tokio::time::sleep_until(end) => return heard,
        }
    }
}

#[tokio::test(start_paused = true)]
async fn after_a_sleep_the_network_may_need_a_moment() {
    let mut app = App::new();
    let session = app.add("a", "p").await;
    app.activate(session, 1).await;
    app.sleep(8 * HOUR);
    let woke = Instant::now();
    assert_eq!(answer_all(&mut app, 20 * SECOND, network).await, []);
    let (_, reply) = app.request().await;
    reply.send(Ok(app.keys(2, HOUR))).unwrap();
    let snapshot = app.settle().await;
    assert_eq!(snapshot.sessions[0].1, State::Active);
    assert!(app.credentials().contains("ASIA2"));
    assert!(woke.elapsed() < MINUTE);
}

#[tokio::test(start_paused = true)]
async fn after_a_sleep_another_failure_has_a_minute() {
    let mut app = App::new();
    let session = app.add("a", "p").await;
    app.activate(session, 1).await;
    app.sleep(8 * HOUR);
    let heard = answer_all(&mut app, 50 * SECOND, busy).await;
    assert!(matches!(&heard[..], [Event::Failed { error, .. }] if *error == busy()));
    let heard = answer_all(&mut app, MINUTE, busy).await;
    assert!(matches!(
        &heard[..],
        [Event::Failed {
            error: Error::KeysEnded,
            ..
        }]
    ));
    assert_eq!(app.credentials(), "");
}

#[tokio::test(start_paused = true)]
async fn waking_forgets_a_try_from_before() {
    let mut app = App::new();
    let session = app.add("a", "p").await;
    app.activate(session, 1).await;
    let (_, hangs) = app.request().await;
    app.sleep(8 * HOUR);
    let woke = Instant::now();
    app.send(Command::Woke);
    let (_, reply) = app.request().await;
    assert_eq!(woke.elapsed(), Duration::ZERO, "at once");
    hangs.send(Err(refused())).unwrap();
    app.settle().await;
    reply.send(Ok(app.keys(2, HOUR))).unwrap();
    let snapshot = app.settle().await;
    assert_eq!(snapshot.sessions[0].1, State::Active);
    assert!(app.credentials().contains("ASIA2"));
    // The clock and the system both tell; that is one time.
    app.send(Command::Woke);
    tokio::time::sleep(MINUTE).await;
    app.settle().await;
    assert!(app.requests.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn a_clock_that_was_set_back_renews_at_once() {
    let mut app = App::new();
    app.sleep(5 * HOUR);
    let session = app.add("a", "p").await;
    app.activate(session, 1).await;
    tokio::time::sleep(MINUTE).await;
    *app.slept.lock().unwrap() -= 30 * SECOND;
    tokio::time::sleep(MINUTE).await;
    assert!(app.requests.try_recv().is_err(), "a small correction");
    *app.slept.lock().unwrap() -= 2 * HOUR;
    let set = Instant::now();
    let (_, reply) = app.request().await;
    assert!(set.elapsed() <= 10 * SECOND);
    reply.send(Ok(app.keys(2, HOUR))).unwrap();
    app.settle().await;
    assert!(app.credentials().contains("ASIA2"));
}

#[tokio::test(start_paused = true)]
async fn an_outage_is_said_once() {
    let mut app = App::new();
    let mut ends = Vec::new();
    for n in 0..5 {
        let session = app.add(&format!("s{n}"), &format!("p{n}")).await;
        app.activate(session, n).await;
        ends.push(app.now() + HOUR);
        tokio::time::sleep(SECOND).await;
    }
    tokio::time::sleep(50 * MINUTE).await;
    assert_eq!(answer_all(&mut app, 30 * SECOND, network).await, []);
    let heard = answer_all(&mut app, 5 * MINUTE, network).await;
    let [Event::NoNetwork { ends_at }] = heard[..] else {
        panic!("{heard:?}")
    };
    let late = ends[0].duration_since(ends_at).unwrap_or_default();
    assert!(ends_at <= ends[0] && late < SECOND);
    // Also a sleep says nothing new.
    app.sleep(HOUR);
    assert_eq!(answer_all(&mut app, 5 * MINUTE, network).await, []);
    for _ in 0..5 {
        let (_, reply) = app.request().await;
        reply.send(Ok(app.keys(9, HOUR))).unwrap();
    }
    assert_eq!(
        answer_all(&mut app, MINUTE, network).await,
        [Event::NetworkBack]
    );

    let heard = answer_all(&mut app, 55 * MINUTE, network).await;
    assert!(matches!(heard[..], [Event::NoNetwork { .. }]), "{heard:?}");
    for (session, _) in app.settle().await.sessions {
        app.send(Command::Stop(session.id()));
    }
    assert_eq!(
        answer_all(&mut app, MINUTE, network).await,
        [Event::NetworkBack]
    );
}

#[tokio::test(start_paused = true)]
async fn a_short_outage_is_not_said() {
    let mut app = App::new();
    let session = app.add("a", "p").await;
    app.activate(session, 1).await;
    tokio::time::sleep(50 * MINUTE).await;
    assert_eq!(answer_all(&mut app, 20 * SECOND, network).await, []);
    app.request().await.1.send(Ok(app.keys(2, HOUR))).unwrap();
    assert_eq!(answer_all(&mut app, 5 * MINUTE, network).await, []);
    // A start is no renewal.
    let other = app.add("b", "q").await;
    app.start(other);
    assert!(matches!(
        &answer_all(&mut app, 5 * MINUTE, network).await[..],
        [Event::Failed { error, .. }] if *error == network()
    ));
}

#[tokio::test(start_paused = true)]
async fn without_a_network_a_session_outlives_its_keys() {
    let mut app = App::new();
    let session = app.add("a", "p").await;
    app.activate(session, 1).await;
    let heard = answer_all(&mut app, 9 * HOUR, network).await;
    assert!(matches!(heard[..], [Event::NoNetwork { .. }]), "{heard:?}");
    assert!(app.credentials().contains("ASIA1"));
    let back = Instant::now();
    let (_, reply) = app.request().await;
    assert!(back.elapsed() <= 30 * SECOND);
    reply.send(Ok(app.keys(2, HOUR))).unwrap();
    app.settle().await;
    assert!(app.credentials().contains("ASIA2"));

    // Another reason ends it.
    let heard = answer_all(&mut app, 2 * HOUR, network).await;
    assert_eq!(heard.len(), 2, "{heard:?}");
    let heard = answer_all(&mut app, MINUTE, busy).await;
    let ended = |e: &Event| matches!(e, Event::Failed { error, .. } if *error == Error::KeysEnded);
    assert!(heard.iter().any(ended), "{heard:?}");
    assert_eq!(app.credentials(), "");
}

#[tokio::test(start_paused = true)]
async fn stop_and_quit_work_without_a_network() {
    let mut app = App::new();
    let (a, b) = (app.add("a", "p").await, app.add("b", "q").await);
    app.activate(a, 1).await;
    app.activate(b, 2).await;
    answer_all(&mut app, 2 * HOUR, network).await;
    app.send(Command::Stop(a));
    app.settle().await;
    let credentials = app.credentials();
    assert!(!credentials.contains("ASIA1") && credentials.contains("ASIA2"));
    app.send(Command::ShutDown);
    app.runner.await.unwrap();
    assert!(
        !app.paths.credentials.exists() || fs::read(&app.paths.credentials).unwrap().is_empty()
    );
}

#[tokio::test(start_paused = true)]
async fn a_refusal_stops_the_session() {
    let mut app = App::new();
    let session = app.add("a", "p").await;
    app.activate(session, 1).await;
    app.request().await.1.send(Err(refused())).unwrap();
    assert_eq!(app.failure().await, refused());
    app.state(session, State::Inactive).await;
    assert_eq!(app.credentials(), "");
}

#[tokio::test(start_paused = true)]
async fn a_busy_aws_or_a_locked_keychain_is_asked_again() {
    let busy = paguri_aws::Error::SlowedDown.into();
    for failure in [busy, Error::KeychainUnavailable] {
        let mut app = App::new();
        let session = app.add("a", "p").await;
        app.activate(session, 1).await;
        app.request().await.1.send(Err(failure.clone())).unwrap();
        assert_eq!(app.failure().await, failure);
        let (_, reply) = app.request().await;
        reply.send(Ok(app.keys(2, HOUR))).unwrap();
        assert_eq!(app.settle().await.sessions[0].1, State::Active);
        assert!(app.credentials().contains("ASIA2"));
    }
}

#[tokio::test(start_paused = true)]
async fn a_source_that_never_answers_does_not_keep_old_keys() {
    let mut app = App::new();
    let session = app.add("a", "p").await;
    app.activate(session, 1).await;
    let _unanswered = app.request().await;
    assert_eq!(app.failure().await, Error::KeysEnded);
    assert_eq!(app.credentials(), "");
}

#[tokio::test(start_paused = true)]
async fn stops_when_somebody_replaced_the_keys() {
    let mut app = App::new();
    let session = app.add("a", "p").await;
    app.activate(session, 1).await;
    let theirs = "[p]\naws_access_key_id = AKIA\naws_secret_access_key = x\n";
    fs::write(&app.paths.credentials, theirs).unwrap();
    let (_, reply) = app.request().await;
    reply.send(Ok(app.keys(2, HOUR))).unwrap();
    assert_eq!(app.failure().await, Error::EntryChanged(name("p")));
    app.state(session, State::Inactive).await;
    assert_eq!(app.credentials(), theirs);
}

// Story 2

async fn question(app: &mut App) -> paguri_core::aws_files::Question {
    loop {
        if let Event::AskToReplace { question, .. } = app.event().await {
            return question;
        }
    }
}

const FOREIGN: &str = "[p]\naws_access_key_id = AKIA\naws_secret_access_key = mine\n[q]\n";

#[tokio::test(start_paused = true)]
async fn asks_before_it_replaces_and_does_nothing_without_an_answer() {
    let mut app = App::with(FOREIGN, "");
    let session = app.add("a", "p").await;
    app.start(session);
    question(&mut app).await;
    assert_eq!(app.settle().await.sessions[0].1, State::Inactive);
    assert!(app.requests.try_recv().is_err());
    assert_eq!(app.credentials(), FOREIGN);
    let files = fs::read_dir(app.folder.path().join(".aws")).unwrap();
    assert_eq!(files.count(), 2);
}

#[tokio::test(start_paused = true)]
async fn replaces_after_a_yes_and_keeps_a_copy() {
    let mut app = App::with(FOREIGN, "[profile p]\nregion = x\nsso_account_id = 1\n");
    let session = app.add("a", "p").await;
    app.start(session);
    let question = question(&mut app).await;
    assert_eq!(question.files.len(), 2);
    app.send(Command::Start {
        session,
        agreement: Some(question.agreement),
    });
    let (_, reply) = app.request().await;
    reply.send(Ok(app.keys(1, HOUR))).unwrap();
    app.state(session, State::Active).await;
    assert!(!app.credentials().contains("AKIA"));
    let copy = fs::read_to_string(&question.files[0].copy).unwrap();
    assert_eq!(copy, FOREIGN);
    let config = fs::read_to_string(&app.paths.config).unwrap();
    assert_eq!(config, "[profile p]\nregion = x\n");
}

#[tokio::test(start_paused = true)]
async fn asks_when_an_entry_appears_while_the_keys_are_on_their_way() {
    let mut app = App::new();
    let session = app.add("a", "p").await;
    app.start(session);
    let (_, reply) = app.request().await;
    fs::write(&app.paths.credentials, FOREIGN).unwrap();
    reply.send(Ok(app.keys(1, HOUR))).unwrap();
    question(&mut app).await;
    app.state(session, State::Inactive).await;
    assert_eq!(app.credentials(), FOREIGN);
}

#[tokio::test(start_paused = true)]
async fn a_region_in_the_config_file_is_no_question() {
    let config = "[profile p]\nregion = x\n";
    let mut app = App::with("", config);
    let session = app.add("a", "p").await;
    app.activate(session, 1).await;
    assert_eq!(fs::read_to_string(&app.paths.config).unwrap(), config);
}

// Story 3

async fn two(app: &mut App) -> (SessionId, SessionId) {
    let first = app.add("ReadOnly", "p").await;
    app.send(Command::AddSession {
        alias: "Administrator".into(),
        kind: SessionKind::IamUser { mfa_device: None },
        profile: name("p"),
        region: "eu-west-1".into(),
    });
    let second = app.settle().await.sessions[1].0.id();
    (first, second)
}

fn states(snapshot: &Snapshot) -> Vec<State> {
    snapshot.sessions.iter().map(|(_, state)| *state).collect()
}

#[tokio::test(start_paused = true)]
async fn the_second_session_takes_the_profile_once_it_has_keys() {
    let mut app = App::new();
    let (first, second) = two(&mut app).await;
    app.activate(first, 1).await;
    app.start(second);
    let (_, reply) = app.request().await;
    let snapshot = app.settle().await;
    assert_eq!(states(&snapshot), [State::Active, State::Pending]);
    assert!(app.credentials().contains("ASIA1"));

    reply.send(Ok(app.keys(2, HOUR))).unwrap();
    let event = loop {
        match app.event().await {
            Event::Changed(_) => {}
            event => break event,
        }
    };
    let expected = Event::StoppedByAnother {
        stopped: first,
        by: second,
        profile: name("p"),
    };
    assert_eq!(event, expected);
    let snapshot = app.settle().await;
    assert_eq!(states(&snapshot), [State::Inactive, State::Active]);
    assert_eq!(app.credentials().matches("[p]").count(), 1);
    assert!(app.credentials().contains("ASIA2"));
}

#[tokio::test(start_paused = true)]
async fn the_first_stays_when_the_second_fails() {
    let mut app = App::new();
    let (first, second) = two(&mut app).await;
    app.activate(first, 1).await;
    let before = app.credentials();
    app.start(second);
    app.request().await.1.send(Err(refused())).unwrap();
    let snapshot = app.settle().await;
    assert_eq!(states(&snapshot), [State::Active, State::Inactive]);
    assert_eq!(app.credentials(), before);
}

#[tokio::test(start_paused = true)]
async fn of_two_starts_the_later_wins() {
    let mut app = App::new();
    let (first, second) = two(&mut app).await;
    app.start(first);
    app.start(second);
    let (_, late) = app.request().await;
    let (asked, reply) = app.request().await;
    assert_eq!(asked.id(), second);
    reply.send(Ok(app.keys(2, HOUR))).unwrap();
    app.state(second, State::Active).await;
    late.send(Ok(app.keys(1, HOUR))).unwrap();
    let snapshot = app.settle().await;
    assert_eq!(states(&snapshot), [State::Inactive, State::Active]);
    assert!(app.credentials().contains("ASIA2"));
}

#[tokio::test(start_paused = true)]
async fn a_stopped_start_does_not_come_back() {
    let mut app = App::new();
    let session = app.add("a", "p").await;
    app.start(session);
    let (_, reply) = app.request().await;
    app.send(Command::Stop(session));
    app.settle().await;
    reply.send(Ok(app.keys(1, HOUR))).unwrap();
    assert_eq!(states(&app.settle().await), [State::Inactive]);
    assert_eq!(app.credentials(), "");
}

#[tokio::test(start_paused = true)]
async fn a_new_region_or_profile_restarts() {
    let mut app = App::new();
    let session = app.add("a", "p").await;
    app.send(Command::AddProfile(name("q")));
    app.activate(session, 1).await;

    let mut changed = app.settle().await.sessions[0].0.clone();
    changed.region = "us-west-2".into();
    app.send(Command::ChangeSession(changed.clone()));
    let (asked, reply) = app.request().await;
    assert_eq!(asked.region, "us-west-2");
    assert_eq!(app.credentials(), "");
    reply.send(Ok(app.keys(2, HOUR))).unwrap();
    app.settle().await;
    assert!(app.credentials().contains("region = us-west-2"));

    changed.profile = name("q");
    app.send(Command::ChangeSession(changed.clone()));
    let (_, reply) = app.request().await;
    reply.send(Ok(app.keys(3, HOUR))).unwrap();
    app.settle().await;
    assert!(app.credentials().starts_with("[q]\n"));
    assert!(!app.credentials().contains("[p]"));

    changed.alias = "b".into();
    app.send(Command::ChangeSession(changed));
    assert_eq!(states(&app.settle().await), [State::Active]);
    assert!(app.requests.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn a_renamed_profile_takes_its_session_along() {
    let mut app = App::new();
    let session = app.add("a", "p").await;
    app.activate(session, 1).await;
    app.send(Command::RenameProfile {
        from: name("p"),
        to: name("q"),
    });
    let (asked, reply) = app.request().await;
    assert_eq!(asked.profile, name("q"));
    reply.send(Ok(app.keys(2, HOUR))).unwrap();
    app.settle().await;
    assert!(app.credentials().starts_with("[q]\n"));
}

#[tokio::test(start_paused = true)]
async fn a_session_of_a_deleted_profile_takes_default_over() {
    let mut app = App::new();
    let in_default = app.add("a", "default").await;
    let moved = app.add("b", "p").await;
    app.activate(in_default, 1).await;
    app.activate(moved, 2).await;
    app.send(Command::DeleteProfile(name("p")));
    let (asked, reply) = app.request().await;
    assert!(asked.profile.is_default());
    reply.send(Ok(app.keys(3, HOUR))).unwrap();
    let snapshot = app.settle().await;
    assert_eq!(states(&snapshot), [State::Inactive, State::Active]);
    assert!(
        app.credentials()
            .starts_with("[default]\naws_access_key_id = ASIA3")
    );
    assert!(!app.credentials().contains("[p]"));
}

fn uses(session: SessionId, profile: &str) -> Command {
    Command::UseProfile {
        session,
        profile: name(profile),
    }
}

#[tokio::test(start_paused = true)]
async fn a_session_gets_a_new_name() {
    let mut app = App::new();
    let session = app.add("a", "p").await;
    app.send(uses(session, "team/new"));
    let snapshot = app.settle().await;
    assert_eq!(snapshot.profiles, ["default", "p", "team/new"].map(name));
    assert_eq!(states(&snapshot), [State::Inactive]);

    app.activate(session, 1).await;
    app.send(uses(session, "team/new"));
    assert_eq!(states(&app.settle().await), [State::Active]);
    assert!(app.requests.try_recv().is_err(), "it has this one");

    app.send(uses(session, "q"));
    let (asked, starting) = app.request().await;
    assert_eq!(asked.profile, name("q"));
    assert_eq!(app.credentials(), "", "the old entry goes first");

    // While it starts.
    app.send(uses(session, "r"));
    let (asked, reply) = app.request().await;
    assert_eq!(asked.profile, name("r"));
    // Nobody waits for these any more.
    let _ = starting.send(Ok(app.keys(2, HOUR)));
    app.settle().await;
    assert_eq!(app.credentials(), "");
    reply.send(Ok(app.keys(3, HOUR))).unwrap();
    app.state(session, State::Active).await;
    assert!(app.credentials().starts_with("[r]\n"));
}

#[tokio::test(start_paused = true)]
async fn a_new_name_of_somebody_else_asks() {
    let mut app = App::with(FOREIGN, "");
    let session = app.add("a", "mine").await;
    app.activate(session, 1).await;
    app.send(uses(session, "p"));
    question(&mut app).await;
    let snapshot = app.settle().await;
    assert_eq!(states(&snapshot), [State::Inactive]);
    assert_eq!(snapshot.sessions[0].0.profile, name("p"));
    assert_eq!(app.credentials(), FOREIGN);
}

#[tokio::test(start_paused = true)]
async fn a_new_name_in_use_stops_the_other_once_the_keys_are_there() {
    let mut app = App::new();
    let first = app.add("a", "p").await;
    let second = app.add("b", "q").await;
    app.activate(first, 1).await;
    app.activate(second, 2).await;
    app.send(uses(second, "p"));
    let (_, reply) = app.request().await;
    let snapshot = app.settle().await;
    assert_eq!(states(&snapshot), [State::Active, State::Pending]);
    reply.send(Ok(app.keys(3, HOUR))).unwrap();
    let snapshot = app.settle().await;
    assert_eq!(states(&snapshot), [State::Inactive, State::Active]);
    assert!(app.credentials().contains("ASIA3"));
}

#[tokio::test(start_paused = true)]
async fn a_name_that_cannot_be_saved_stops_nothing() {
    let mut app = App::new();
    let session = app.add("a", "p").await;
    app.activate(session, 1).await;
    let before = app.credentials();
    let file = app.folder.path().join("paguri/workspace.json");
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    app.send(uses(session, "q"));
    assert!(matches!(app.failure().await, Error::Core(_)));
    let snapshot = app.settle().await;
    assert_eq!(states(&snapshot), [State::Active]);
    assert_eq!(snapshot.profiles, ["default", "p"].map(name));
    assert_eq!(app.credentials(), before);
}

#[tokio::test(start_paused = true)]
async fn a_default_region_is_kept_and_restarts_nothing() {
    let mut app = App::new();
    let session = app.add("a", "p").await;
    app.activate(session, 1).await;
    app.send(Command::SetDefaultRegion("eu west 1".into()));
    app.failure().await;
    app.send(Command::SetDefaultRegion("eu-west-1".into()));
    let snapshot = app.settle().await;
    assert_eq!(snapshot.default_region, "eu-west-1");
    assert_eq!(states(&snapshot), [State::Active]);
    assert!(app.requests.try_recv().is_err());

    app.send(Command::ShutDown);
    app.runner.await.unwrap();
    let mut app = App::open(app.folder);
    assert_eq!(app.settle().await.default_region, "eu-west-1");
}

#[tokio::test(start_paused = true)]
async fn a_change_that_fails_stops_nothing() {
    let mut app = App::new();
    let session = app.add("a", "default").await;
    app.activate(session, 1).await;
    app.send(Command::DeleteProfile(ProfileName::default()));
    assert!(matches!(app.failure().await, Error::Core(_)));
    assert_eq!(states(&app.settle().await), [State::Active]);
}

#[tokio::test(start_paused = true)]
async fn a_deleted_session_stops_first() {
    let mut app = App::new();
    let session = app.add("a", "p").await;
    app.activate(session, 1).await;
    app.send(Command::DeleteSession(session));
    // The keychain works on another thread, however long that takes.
    app.snapshot(|s| s.sessions.is_empty()).await;
    assert_eq!(app.credentials(), "");
}

// Story 4

#[tokio::test(start_paused = true)]
async fn the_start_after_a_kill_cleans_up() {
    let mut app = App::with("[q]\na = b", "");
    let session = app.add("a", "p").await;
    app.activate(session, 1).await;
    app.runner.abort();
    let _ = (&mut app.runner).await;
    assert!(app.credentials().contains("ASIA1"));

    let mut again = App::open(app.folder);
    assert_eq!(states(&again.settle().await), [State::Inactive]);
    assert_eq!(again.credentials(), "[q]\na = b");
}

#[tokio::test(start_paused = true)]
async fn what_cannot_be_cleaned_up_is_reported() {
    let mut app = App::new();
    let session = app.add("a", "p").await;
    app.activate(session, 1).await;
    app.runner.abort();
    let _ = (&mut app.runner).await;
    fs::write(&app.paths.credentials, "stray\n").unwrap();

    let mut again = App::open(app.folder);
    let error = again.failure().await;
    assert!(matches!(
        error,
        Error::Core(paguri_core::Error::NotUnderstood { .. })
    ));
}

#[tokio::test(start_paused = true)]
async fn a_newer_workspace_starts_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let workspace: PathBuf = folder.path().join("workspace.json");
    fs::write(&workspace, r#"{"version": 99}"#).unwrap();
    let config = Config {
        folder: folder.path().into(),
        paths: Paths::new(None, None, folder.path()),
        program: std::env::current_exe().unwrap(),
        source: Arc::new(|_, _| Box::pin(async { Err(network()) })),
        sso: common::Aws::new(0, false).sso(),
        saml: common::saml(),
        iam: common::iam(),
        updates: None,
        now: Arc::new(SystemTime::now),
    };
    let error = prepare(config).err().unwrap();
    assert!(matches!(
        error,
        Error::Core(paguri_core::Error::NewerWorkspace { .. })
    ));
}

/// On its own thread and with the real clock, as the app runs it.
#[test]
fn shutting_down_stops_every_session() {
    let folder = tempfile::tempdir().unwrap();
    let paths = Paths::new(None, None, folder.path());
    let service = Service::start(Config {
        folder: folder.path().join("paguri"),
        paths: paths.clone(),
        program: std::env::current_exe().unwrap(),
        source: Arc::new(|_, session| {
            Box::pin(async move {
                let value = || session.profile.as_str().to_owned().into();
                let ends_at = SystemTime::now() + HOUR;
                Ok(Keys::new(value(), value(), value(), ends_at).unwrap())
            })
        }),
        sso: common::Aws::new(0, false).sso(),
        saml: common::saml(),
        iam: common::iam(),
        updates: None,
        now: Arc::new(SystemTime::now),
    })
    .unwrap();
    let mut events = service.commands().listen();
    for profile in ["p", "q"] {
        service.commands().send(Command::AddProfile(name(profile)));
        service.commands().send(Command::AddSession {
            alias: profile.into(),
            kind: SessionKind::IamUser { mfa_device: None },
            profile: name(profile),
            region: "eu-west-1".into(),
        });
    }
    let mut started = false;
    while let Some(event) = events.blocking_recv() {
        let Event::Changed(snapshot) = event else {
            panic!("{event:?}");
        };
        if snapshot.sessions.len() == 2 && !started {
            started = true;
            for (session, _) in &snapshot.sessions {
                service.commands().send(Command::Start {
                    session: session.id(),
                    agreement: None,
                });
            }
        }
        if states(&snapshot) == [State::Active, State::Active] {
            break;
        }
    }
    assert!(paths.credentials.exists());
    service.shut_down();
    assert!(!paths.credentials.exists());
}

// 009

const THEIRS: (&str, &str) = ("# mine\n[q]\na = b", "[profile p]\noutput = json");

/// With `credential-process-method`.
async fn asked_by_tools(credentials: &str, config: &str) -> App {
    let mut app = App::with(credentials, config);
    app.send(Command::SetMethod(Method::CredentialProcess));
    assert_eq!(app.settle().await.method, Method::CredentialProcess);
    app
}

/// No key is anywhere on disk.
fn no_key(app: &App) {
    for folder in [".aws", "paguri"] {
        for file in fs::read_dir(app.folder.path().join(folder)).unwrap() {
            let content = fs::read_to_string(file.unwrap().path()).unwrap();
            assert!(!content.contains("ASIA"), "{content}");
        }
    }
}

#[tokio::test(start_paused = true)]
async fn tools_ask_and_no_key_is_written() {
    let mut app = asked_by_tools(THEIRS.0, THEIRS.1).await;
    let session = app.add("Example Corp", "p").await;
    app.activate(session, 1).await;
    let config = app.config();
    let lines: Vec<_> = config.lines().collect();
    let command = format!("session generate {}", session.number());
    assert!(lines[1].starts_with("credential_process = ") && lines[1].ends_with(&command));
    assert_eq!(lines[2..], ["region = eu-west-1", "output = json"]);
    assert_eq!(app.credentials(), THEIRS.0);
    assert_eq!(app.handed_out(session).await.unwrap(), "ASIA1");
    no_key(&app);

    for n in 2..4 {
        let (_, reply) = app.request().await;
        reply.send(Ok(app.keys(n, HOUR))).unwrap();
        app.settle().await;
        assert_eq!(app.handed_out(session).await.unwrap(), format!("ASIA{n}"));
        assert_eq!(app.config(), config, "a renewal writes nothing");
    }
    no_key(&app);
    app.send(Command::Stop(session));
    app.state(session, State::Inactive).await;
    assert_eq!((&*app.credentials(), &*app.config()), THEIRS);
}

#[tokio::test(start_paused = true)]
async fn asking_asks_aws_for_nothing_while_the_keys_are_valid() {
    for method in [Method::CredentialFile, Method::CredentialProcess] {
        let mut app = App::new();
        app.send(Command::SetMethod(method));
        let session = app.add("a", "p").await;
        app.activate(session, 1).await;
        for _ in 0..100 {
            assert_eq!(app.handed_out(session).await.unwrap(), "ASIA1");
        }
        assert!(app.requests.try_recv().is_err());
        // The renewal of the last ten minutes is on its way, and stays the only one.
        let (_, reply) = app.request().await;
        for _ in 0..100 {
            assert_eq!(app.handed_out(session).await.unwrap(), "ASIA1");
        }
        assert!(app.requests.try_recv().is_err());
        reply.send(Ok(app.keys(2, HOUR))).unwrap();
        app.settle().await;
        assert_eq!(app.handed_out(session).await.unwrap(), "ASIA2");
    }
}

#[tokio::test(start_paused = true)]
async fn an_entry_in_the_config_file_follows_the_session() {
    let mut app = asked_by_tools(THEIRS.0, THEIRS.1).await;
    let (first, second) = two(&mut app).await;
    app.activate(first, 1).await;
    app.activate(second, 2).await;
    let config = app.config();
    assert_eq!(config.matches("credential_process").count(), 1);
    assert!(config.contains(&format!("session generate {}\n", second.number())));
    assert!(app.handed_out(first).await.is_err());

    // Another region restarts it, another profile moves it.
    let sessions = app.settle().await.sessions;
    let mut session = sessions[1].0.clone();
    session.region = "us-east-1".into();
    app.send(Command::ChangeSession(session));
    app.request().await.1.send(Ok(app.keys(3, HOUR))).unwrap();
    app.state(second, State::Active).await;
    assert!(app.config().contains("region = us-east-1\n"));
    app.send(uses(second, "other"));
    app.request().await.1.send(Ok(app.keys(4, HOUR))).unwrap();
    app.state(second, State::Active).await;
    assert!(app.config().starts_with(THEIRS.1));
    assert!(app.config().contains("[profile other]\n"));
    app.send(Command::ShutDown);
    app.runner.await.unwrap();
    let content = fs::read_to_string(&app.paths.config).unwrap();
    assert_eq!(content, THEIRS.1);
}

#[tokio::test(start_paused = true)]
async fn another_region_of_the_person_is_asked_about() {
    let config = "[profile p]\nregion = us-east-1\n";
    let mut app = asked_by_tools("", config).await;
    let session = app.add("a", "p").await;
    app.start(session);
    let question = question(&mut app).await;
    assert!(app.requests.try_recv().is_err());
    assert_eq!(app.config(), config);
    app.send(Command::Start {
        session,
        agreement: Some(question.agreement),
    });
    app.request().await.1.send(Ok(app.keys(1, HOUR))).unwrap();
    app.state(session, State::Active).await;
    assert!(app.config().contains("eu-west-1") && !app.config().contains("us-east-1"));
    assert_eq!(fs::read_to_string(&question.files[0].copy).unwrap(), config);
}

#[tokio::test(start_paused = true)]
async fn another_method_stops_every_session() {
    let mut app = App::with(THEIRS.0, THEIRS.1);
    let active = app.add("a", "p").await;
    let starting = app.add("b", "r").await;
    app.activate(active, 1).await;
    app.start(starting);
    let (_, reply) = app.request().await;
    app.send(Command::SetMethod(Method::CredentialFile));
    let same = app.settle().await;
    assert_eq!(states(&same), [State::Active, State::Pending]);

    app.send(Command::SetMethod(Method::CredentialProcess));
    let changed = app.settle().await;
    assert_eq!(states(&changed), [State::Inactive, State::Inactive]);
    assert_eq!((&*app.credentials(), &*app.config()), THEIRS);
    let _ = reply.send(Ok(app.keys(2, HOUR)));
    assert_eq!(states(&app.settle().await), [State::Inactive; 2]);

    // Kept, also for the next start of Paguri.
    app.activate(active, 3).await;
    app.runner.abort();
    let _ = app.runner.await;
    let mut app = App::open(app.folder);
    let snapshot = app.settle().await;
    assert_eq!(snapshot.method, Method::CredentialProcess);
    assert_eq!((&*app.credentials(), &*app.config()), THEIRS, "cleaned up");
}

#[tokio::test(start_paused = true)]
async fn an_entry_that_could_not_go_goes_at_the_next_start() {
    let mut app = App::with(THEIRS.0, "");
    let session = app.add("a", "p").await;
    app.activate(session, 1).await;
    let whole = app.credentials();
    fs::write(&app.paths.credentials, format!("stray\n{whole}")).unwrap();
    app.send(Command::SetMethod(Method::CredentialProcess));
    let error = app.failure().await;
    assert!(matches!(error, Error::Core(_)), "{error:?}");
    fs::write(&app.paths.credentials, whole).unwrap();
    app.activate(session, 2).await;
    assert_eq!(app.credentials(), THEIRS.0, "tools would prefer its keys");
    no_key(&app);
}

#[tokio::test(start_paused = true)]
async fn says_why_there_are_no_keys() {
    let mut app = asked_by_tools("", "").await;
    let session = app.add("Example\u{a0}Corp", "p").await;
    let off = "Example\u{a0}Corp is not active. Start it in Paguri, then try again.";
    assert_eq!(app.handed_out(session).await.unwrap_err(), off);
    app.start(session);
    let (_, reply) = app.request().await;
    assert_eq!(app.handed_out(session).await.unwrap_err(), off, "starting");
    reply.send(Ok(app.keys(1, HOUR))).unwrap();
    app.state(session, State::Active).await;
    let gone = key(app.ask(99)).await.unwrap_err();
    assert_eq!(
        gone,
        "Paguri does not have this session any more. Start one with this profile, then try again."
    );

    // The keys end without a network, which stops nothing.
    answer_all(&mut app, 2 * HOUR, network).await;
    assert_eq!(
        app.handed_out(session).await.unwrap_err(),
        "The keys have ended and Paguri cannot reach AWS. Try again when the network is back."
    );
}

#[tokio::test(start_paused = true)]
async fn after_a_sleep_tools_wait_for_the_new_keys() {
    let mut app = asked_by_tools("", "").await;
    let session = app.add("a", "p").await;
    app.activate(session, 1).await;
    app.sleep(8 * HOUR);
    let asked_at = Instant::now();
    let waiting: Vec<_> = (0..10).map(|_| app.ask(session.number())).collect();
    let (_, reply) = app.request().await;
    assert!(asked_at.elapsed() < SECOND, "not at the next look");
    // The network needs a moment after waking, and that is no answer yet.
    reply.send(Err(network())).unwrap();
    let (_, reply) = app.request().await;
    assert!(app.requests.try_recv().is_err(), "one request for all");
    reply.send(Ok(app.keys(2, HOUR))).unwrap();
    for answers in waiting {
        assert_eq!(key(answers).await.unwrap(), "ASIA2");
    }
    assert!(asked_at.elapsed() < 20 * SECOND);
}

#[tokio::test(start_paused = true)]
async fn tools_that_wait_hear_why_it_was_for_nothing() {
    for stops in [true, false] {
        let mut app = asked_by_tools("", "").await;
        let session = app.add("a", "p").await;
        app.activate(session, 1).await;
        app.sleep(8 * HOUR);
        let waiting = app.ask(session.number());
        let (_, reply) = app.request().await;
        if stops {
            app.send(Command::Stop(session));
        } else {
            reply.send(Err(refused())).unwrap();
        }
        assert_eq!(
            key(waiting).await.unwrap_err(),
            "a is not active. Start it in Paguri, then try again."
        );
    }
    // A network that does not come back within the minute after waking.
    let mut app = asked_by_tools("", "").await;
    let session = app.add("a", "p").await;
    app.activate(session, 1).await;
    app.sleep(8 * HOUR);
    let waiting = app.ask(session.number());
    answer_all(&mut app, 2 * MINUTE, network).await;
    let why = key(waiting).await.unwrap_err();
    assert!(
        why.starts_with("The keys have ended and Paguri cannot"),
        "{why}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_program_that_cannot_be_run_starts_nothing() {
    let folder = || {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir(folder.path().join(".aws")).unwrap();
        folder
    };
    let (gone, odd) = (folder(), folder());
    let program = gone.path().join("moved");
    let mut app = App::run_by(gone, program);
    let session = app.add("a", "p").await;
    // Nobody runs it with the other method.
    app.activate(session, 1).await;
    app.send(Command::SetMethod(Method::CredentialProcess));
    app.start(session);
    assert_eq!(app.failure().await, Error::ProgramGone);
    assert!(app.requests.try_recv().is_err());
    assert_eq!((app.credentials(), app.config()), ("".into(), "".into()));

    let program = odd.path().join("a#b");
    fs::write(&program, "").unwrap();
    let mut app = App::run_by(odd, program);
    app.send(Command::SetMethod(Method::CredentialProcess));
    let session = app.add("a", "p").await;
    app.start(session);
    assert_eq!(
        app.failure().await,
        Error::Core(paguri_core::Error::PathNotUsable)
    );
    assert!(app.requests.try_recv().is_err());
    assert_eq!(app.config(), "");
}
