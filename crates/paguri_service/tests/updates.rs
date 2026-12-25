//! 011: the check for a new version, and removing everything.

mod common;

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::Aws;
use paguri_aws::Client;
use paguri_aws::stand_in::Answer;
use paguri_core::aws_files::Paths;
use paguri_core::profile::ProfileName;
use paguri_core::session::SessionKind;
use paguri_core::workspace::Store;
use paguri_service::keychain::Keychain as _;
use paguri_service::{Command, Commands, Config, Event, Updates, erase, prepare};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

const HOUR: Duration = Duration::from_secs(3600);
const DAY: Duration = Duration::from_secs(24 * 3600);

/// None: no connection.
#[derive(Clone)]
struct GitHub(Arc<Mutex<(Option<&'static str>, usize)>>);

impl GitHub {
    fn new(newest: Option<&'static str>) -> Self {
        Self(Arc::new(Mutex::new((newest, 0))))
    }

    fn says(&self, newest: Option<&'static str>) {
        self.0.lock().unwrap().0 = newest;
    }

    fn asked(&self) -> usize {
        self.0.lock().unwrap().1
    }
}

struct App {
    commands: Commands,
    events: mpsc::UnboundedReceiver<Event>,
    runner: JoinHandle<()>,
}

impl App {
    fn open(folder: &Path, github: &GitHub) -> Self {
        let aws = Aws::new(0, false);
        let clock = aws.clock.clone();
        let github = github.clone();
        let client = Client::stand_in("us-east-1", move |_| {
            let mut github = github.0.lock().unwrap();
            github.1 += 1;
            let answer = github.0.map_or(Answer::NoConnection, |tag| {
                Answer::Ok(format!(r#"[{{"tag_name": "{tag}"}}]"#))
            });
            async { answer }
        });
        let config = Config {
            folder: folder.join("paguri"),
            paths: Paths::new(None, None, folder),
            program: std::env::current_exe().unwrap(),
            source: Arc::new(|_, _| Box::pin(std::future::pending())),
            sso: aws.sso(),
            saml: common::saml(),
            iam: common::iam(),
            updates: Updates::new("0.1.0", client),
            now: Arc::new(move || clock.now()),
        };
        let (commands, runner) = prepare(config).unwrap();
        Self {
            events: commands.listen(),
            commands,
            runner: tokio::spawn(runner.run()),
        }
    }

    /// The versions it tells of in this time.
    async fn told(&mut self, time: Duration) -> Vec<String> {
        tokio::time::sleep(time).await;
        let mut told = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            assert!(!matches!(event, Event::Failed { .. }), "{event:?}");
            if let Event::NewVersion(version) = event {
                told.push(version.to_string());
            }
        }
        told
    }

    async fn end(self) {
        self.commands.send(Command::ShutDown);
        self.runner.await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn tells_once_of_each_version() {
    let folder = tempfile::tempdir().unwrap();
    let github = GitHub::new(Some("v0.1.0"));
    let mut app = App::open(folder.path(), &github);
    assert!(app.told(HOUR).await.is_empty());
    assert_eq!(github.asked(), 1, "at the start");
    github.says(Some("v0.2.0"));
    assert!(app.told(22 * HOUR).await.is_empty());
    assert_eq!(github.asked(), 1);
    assert_eq!(app.told(2 * HOUR).await, ["0.2.0"]);
    assert!(app.told(DAY).await.is_empty());
    assert_eq!(github.asked(), 3);
    app.end().await;

    let mut app = App::open(folder.path(), &github);
    assert!(app.told(HOUR).await.is_empty(), "also after a start");
    github.says(Some("v0.3.0"));
    assert_eq!(app.told(DAY).await, ["0.3.0"]);
}

#[tokio::test(start_paused = true)]
async fn a_failure_is_silent_and_tried_again() {
    let folder = tempfile::tempdir().unwrap();
    let github = GitHub::new(None);
    let mut app = App::open(folder.path(), &github);
    assert!(app.told(HOUR / 2).await.is_empty());
    assert_eq!(github.asked(), 1);
    github.says(Some("v0.2.0"));
    assert_eq!(app.told(HOUR).await, ["0.2.0"]);
    assert_eq!(github.asked(), 2);
}

#[tokio::test(start_paused = true)]
async fn turned_off_it_asks_nobody() {
    let folder = tempfile::tempdir().unwrap();
    let github = GitHub::new(Some("v0.1.0"));
    let mut app = App::open(folder.path(), &github);
    app.told(HOUR).await;
    app.commands.send(Command::LookForVersions(false));
    github.says(Some("v0.2.0"));
    assert!(app.told(3 * DAY).await.is_empty());
    app.end().await;
    let mut app = App::open(folder.path(), &github);
    assert!(app.told(3 * DAY).await.is_empty());
    assert_eq!(github.asked(), 1);
    app.commands.send(Command::LookForVersions(true));
    assert_eq!(app.told(HOUR).await, ["0.2.0"]);
}

#[tokio::test]
async fn erasing_leaves_only_what_is_not_ours() {
    const MINE: &str = "# mine\n[q]\na = b";
    let folder = tempfile::tempdir().unwrap();
    let data = folder.path().join("paguri");
    let paths = Paths::new(None, None, folder.path());
    fs::create_dir(folder.path().join(".aws")).unwrap();
    fs::write(&paths.credentials, MINE).unwrap();
    let mut store = Store::open(data.clone()).unwrap();
    let filled = store.change(|w| {
        let start_url = "https://example.awsapps.com/start";
        w.add_integration("Example Corp".into(), start_url, "eu-west-1".into())?;
        let kind = SessionKind::IamUser { mfa_device: None };
        w.add_session(
            "CI".into(),
            kind,
            ProfileName::new("default")?,
            "eu-west-1".into(),
        )
    });
    let session = filled.unwrap();
    // What a killed Paguri leaves.
    let keys = paguri_core::keys::Keys::new(
        "ASIA1".into(),
        "s".into(),
        "t".into(),
        std::time::SystemTime::now() + HOUR,
    )
    .unwrap();
    let entry = paguri_core::aws_files::Entry::Keys(&keys);
    let profile = ProfileName::new("default").unwrap();
    paguri_core::aws_files::put(&mut store, &paths, &profile, entry, "eu-west-1", None).unwrap();
    let integration = store.workspace().integrations()[0].id();
    drop(store);
    fs::create_dir_all(data.join("saml/1")).unwrap();
    fs::write(data.join("window.json"), "{}").unwrap();

    let keychain = Aws::new(0, false).keychain;
    let names = [
        format!("integration-{}", integration.number()),
        format!("session-{}", session.number()),
    ];
    let locked: HashMap<_, _> = keychain.lock();
    assert!(erase(&data, &paths, &keychain).is_err());
    assert!(data.join("workspace.json").exists(), "to try it again");
    keychain.unlock(locked);
    for name in names.iter().map(String::as_str).chain(["other"]) {
        keychain.write(name, &"s".into()).unwrap();
    }
    erase(&data, &paths, &keychain).unwrap();
    assert_eq!(keychain.len(), 1, "that of another program");
    assert_eq!(fs::read_to_string(&paths.credentials).unwrap(), MINE);
    let left = fs::read_dir(&data).unwrap();
    let left: Vec<_> = left.map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left, ["aws-files.lock"], "goes with the folder");
}
