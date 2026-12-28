//! 011: the check for a new version, and removing everything. 014: updates.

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
use paguri_service::{
    Check, Command, Commands, Config, Event, Install, Snapshot, Stage, Updates, erase, prepare,
};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

const HOUR: Duration = Duration::from_secs(3600);
const DAY: Duration = Duration::from_secs(24 * 3600);

/// The newest version, None: no connection. How often it was asked for that. Files of the release that
/// are not those of the fixtures, and the names of all that were fetched.
#[derive(Clone)]
struct GitHub(Arc<Mutex<(Option<&'static str>, usize)>>, Arc<Mutex<Files>>);

#[derive(Default)]
struct Files {
    changed: HashMap<&'static str, Vec<u8>>,
    fetched: Vec<String>,
}

const LIST: &str = "SHA256SUMS.txt";
const SIGNATURE: &str = "SHA256SUMS.txt.minisig";
const PACKAGE: &str = "paguri-0.2.0-linux-x86_64.tar.gz";

fn fixture(name: &str) -> Vec<u8> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/updates");
    fs::read(folder.join(name)).unwrap()
}

impl GitHub {
    fn new(newest: Option<&'static str>) -> Self {
        Self(Arc::new(Mutex::new((newest, 0))), Arc::default())
    }

    fn answer(&self, url: &str) -> Answer {
        let mut github = self.0.lock().unwrap();
        let Some(tag) = github.0 else {
            github.1 += 1;
            return Answer::NoConnection;
        };
        let download = format!("https://github.com/shoaldev/paguri/releases/download/{tag}/");
        if let Some(name) = url.strip_prefix(&download) {
            let mut files = self.1.lock().unwrap();
            files.fetched.push(name.into());
            let changed = files.changed.get(name).cloned();
            return Answer::File(changed.unwrap_or_else(|| fixture(name)));
        }
        github.1 += 1;
        let files = [LIST, SIGNATURE, PACKAGE].map(|name| format!(r#"{{"name": "{name}"}}"#));
        let files = files.join(",");
        Answer::Ok(format!(r#"[{{"tag_name": "{tag}", "assets": [{files}]}}]"#))
    }

    fn change(&self, name: &'static str, file: Option<Vec<u8>>) {
        let mut files = self.1.lock().unwrap();
        files.changed.remove(name);
        files.changed.extend(file.map(|file| (name, file)));
    }

    /// Since the last time.
    fn fetched(&self) -> Vec<String> {
        std::mem::take(&mut self.1.lock().unwrap().fetched)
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
    /// One that only tells.
    fn open(folder: &Path, github: &GitHub) -> Self {
        let program = std::env::current_exe().unwrap();
        Self::with(folder, github, |c| Updates::new("0.1.0", c, &program))
    }

    fn with(
        folder: &Path,
        github: &GitHub,
        updates: impl FnOnce(Client) -> Option<Updates>,
    ) -> Self {
        let aws = Aws::new(0, false);
        let clock = aws.clock.clone();
        let github = github.clone();
        let client = Client::stand_in("us-east-1", move |request| {
            let answer = github.answer(&request.url);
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
            updates: updates(client),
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

// 014

/// What the service says of updates.
#[derive(Debug, PartialEq)]
enum Said {
    New,
    Ready,
    Failed(String),
    Restart,
}

impl App {
    /// One that replaces the app in `folder`.
    fn own(folder: &Path, github: &GitHub) -> Self {
        let app = folder.join("paguri.app");
        fs::create_dir_all(&app).unwrap();
        Self::with(folder, github, |client| {
            Some(Updates {
                running: "0.1.0".parse().unwrap(),
                client: Arc::new(client),
                install: Some(Install {
                    app,
                    program: "bin/paguri",
                    packed: "paguri.app",
                    package: "linux-x86_64.tar.gz".into(),
                }),
                key: include_str!("fixtures/updates/test.pub"),
            })
        })
    }

    /// What it said in this time, and the last state.
    async fn hear(&mut self, time: Duration) -> (Vec<Said>, Option<Snapshot>) {
        tokio::time::sleep(time).await;
        let (mut said, mut last) = (Vec::new(), None);
        while let Ok(event) = self.events.try_recv() {
            said.push(match event {
                Event::Changed(snapshot) => {
                    last = Some(snapshot);
                    continue;
                }
                Event::NewVersion(_) => Said::New,
                Event::UpdateReady(_) => Said::Ready,
                Event::UpdateFailed { why, .. } => Said::Failed(why),
                Event::Restart => Said::Restart,
                other => panic!("{other:?}"),
            });
        }
        (said, last)
    }

    /// The same for a minute, with the stage.
    async fn stage(&mut self) -> (Vec<Said>, Option<Stage>) {
        let (said, last) = self.hear(HOUR / 60).await;
        let newer = last.expect("a change").versions.newer;
        (said, newer.map(|n| n.stage))
    }

    async fn after(&mut self, command: Command) -> (Vec<Said>, Option<Stage>) {
        self.commands.send(command);
        self.stage().await
    }
}

#[tokio::test(start_paused = true)]
async fn a_newer_version_is_fetched_and_ready() {
    let folder = tempfile::tempdir().unwrap();
    let github = GitHub::new(Some("v0.2.0"));
    let mut app = App::own(folder.path(), &github);
    assert_eq!(app.stage().await, (vec![Said::Ready], Some(Stage::Ready)));
    assert_eq!(github.fetched(), [LIST, SIGNATURE, PACKAGE]);
    let package = folder.path().join("paguri/update/files").join(PACKAGE);
    assert_eq!(fs::read(package).unwrap(), fixture(PACKAGE));
    let (said, _) = app.hear(2 * DAY).await;
    assert!(said.is_empty(), "once");
    assert!(github.fetched().is_empty(), "once");
    // The computer shuts down.
    app.end().await;
    assert!(!folder.path().join("paguri/update/pending.json").exists());
}

#[tokio::test(start_paused = true)]
async fn what_is_not_signed_is_not_tried_again() {
    for (name, file, why) in [
        (SIGNATURE, fixture("another-key.minisig"), "not signed"),
        (SIGNATURE, vec![0xff], "not signed"),
        (LIST, b"0  x".to_vec(), "not signed"),
    ] {
        let folder = tempfile::tempdir().unwrap();
        let github = GitHub::new(Some("v0.2.0"));
        github.change(name, Some(file));
        let mut app = App::own(folder.path(), &github);
        let (said, stage) = app.stage().await;
        assert!(
            matches!(&said[..], [Said::Failed(w)] if w.contains(why)),
            "{said:?}"
        );
        assert!(matches!(stage, Some(Stage::Failed(_))));
        assert_eq!(github.fetched(), [LIST, SIGNATURE], "not the package");
        assert!(!folder.path().join("paguri/update/files").exists());
        github.change(name, None);
        assert!(app.hear(2 * DAY).await.0.is_empty());
        app.end().await;
        let mut app = App::own(folder.path(), &github);
        assert_eq!(app.stage().await, (vec![], Some(Stage::Out)));
        assert!(github.fetched().is_empty());
    }
}

#[tokio::test(start_paused = true)]
async fn a_download_that_was_changed_on_the_way_is_tried_again() {
    let folder = tempfile::tempdir().unwrap();
    let github = GitHub::new(Some("v0.2.0"));
    github.change(PACKAGE, Some(b"half".to_vec()));
    let mut app = App::own(folder.path(), &github);
    let (said, stage) = app.stage().await;
    assert!(said.is_empty());
    assert!(matches!(stage, Some(Stage::Failed(_))), "{stage:?}");
    github.change(PACKAGE, None);
    let (said, last) = app.hear(HOUR).await;
    assert_eq!(said, [Said::Ready]);
    assert_eq!(last.unwrap().versions.newer.unwrap().stage, Stage::Ready);
}

#[tokio::test(start_paused = true)]
async fn turned_off_only_the_person_updates() {
    let folder = tempfile::tempdir().unwrap();
    let github = GitHub::new(Some("v0.1.0"));
    let mut app = App::own(folder.path(), &github);
    app.hear(HOUR).await;
    app.commands.send(Command::LookForVersions(false));
    github.says(Some("v0.2.0"));
    app.hear(2 * DAY).await;
    assert_eq!(github.asked(), 1);
    let offered = app.after(Command::CheckForVersions).await;
    assert_eq!(offered, (vec![], Some(Stage::Offered)));
    assert!(github.fetched().is_empty());
    let ready = app.after(Command::DownloadUpdate).await;
    assert_eq!(ready, (vec![Said::Ready], Some(Stage::Ready)));
    app.commands.send(Command::Quit);
    app.runner.await.unwrap();
    assert!(!folder.path().join("paguri/update/pending.json").exists());
}

#[tokio::test(start_paused = true)]
async fn a_skipped_version_is_gone_until_the_next() {
    let folder = tempfile::tempdir().unwrap();
    let github = GitHub::new(Some("v0.2.0"));
    let mut app = App::own(folder.path(), &github);
    app.stage().await;
    assert_eq!(app.after(Command::SkipVersion).await, (vec![], None));
    assert!(!folder.path().join("paguri/update/files").exists());
    app.end().await;
    let mut app = App::own(folder.path(), &github);
    assert_eq!(app.stage().await, (vec![], None));
    github.says(Some("v0.3.0"));
    let (said, _) = app.hear(DAY).await;
    // It has no package for this computer.
    assert_eq!(said, [Said::New]);
}

#[tokio::test(start_paused = true)]
async fn a_look_says_what_came_of_it() {
    let folder = tempfile::tempdir().unwrap();
    let github = GitHub::new(None);
    let mut app = App::own(folder.path(), &github);
    let (_, last) = app.hear(HOUR / 60).await;
    let last = last.unwrap().versions;
    assert_eq!(
        (last.check, last.installs_itself),
        (Some(Check::Failed), true)
    );
    github.says(Some("v0.1.0"));
    app.commands.send(Command::CheckForVersions);
    let (_, last) = app.hear(HOUR / 60).await;
    assert!(matches!(last.unwrap().versions.check, Some(Check::Done(_))));
}

#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn a_restart_or_quit_hands_it_to_the_helper() {
    for restart in [true, false] {
        let folder = tempfile::tempdir().unwrap();
        let github = GitHub::new(Some("v0.2.0"));
        let mut app = App::own(folder.path(), &github);
        app.stage().await;
        if restart {
            app.commands.send(Command::RestartToUpdate);
            assert_eq!(app.hear(HOUR / 60).await.0, [Said::Restart]);
        }
        app.commands.send(Command::Quit);
        app.runner.await.unwrap();
        // The helper is a copy of this test, which waits for its end and does nothing.
        let pending = folder.path().join("paguri/update/pending.json");
        let pending = fs::read_to_string(pending).unwrap();
        assert!(
            pending.contains(&format!(r#""restart":{restart}"#)),
            "{pending}"
        );
        let staging = format!(".paguri-update-{}", std::process::id());
        let new = folder.path().join(staging).join("paguri.app/bin/paguri");
        assert!(new.exists());
    }
}

#[tokio::test(start_paused = true)]
async fn a_start_says_what_the_last_update_could_not() {
    for (refused, tried) in [(false, false), (true, true)] {
        let folder = tempfile::tempdir().unwrap();
        let update = folder.path().join("paguri/update");
        fs::create_dir_all(&update).unwrap();
        let result = format!(r#"{{"version": "0.2.0", "why": "No.", "refused": {refused}}}"#);
        fs::write(update.join("result.json"), result).unwrap();
        let github = GitHub::new(Some("v0.2.0"));
        let mut app = App::own(folder.path(), &github);
        let failed = Stage::Failed("No.".into());
        let (said, stage) = app.stage().await;
        assert_eq!(
            (said, stage),
            (vec![Said::Failed("No.".into())], Some(failed))
        );
        assert!(github.fetched().is_empty());
        app.end().await;
        let mut app = App::own(folder.path(), &github);
        app.stage().await;
        assert_eq!(!github.fetched().is_empty(), tried, "refused: {refused}");
    }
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
