//! SC-004: made-up keys go through every kind of error, every event and the workspace file, and none
//! comes out.

mod common;

use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use paguri_core::aws_files::Paths;
use paguri_core::keys::Keys;
use paguri_core::profile::ProfileName;
use paguri_core::session::{SessionId, SessionKind, State};
use paguri_core::workspace::Method;
use paguri_service::{Command, Commands, Config, Event, prepare};
use tokio::sync::mpsc;

/// In every key here, and in the lines of the user.
const SECRET: &str = "HIDDEN";

#[derive(Clone, Copy)]
enum Damage {
    None,
    Foreign,
    Broken,
    ReadOnly,
}

fn damage(paths: &Paths, damage: Damage) {
    let foreign = format!("[p]\naws_secret_access_key = {SECRET}-user\n");
    let content = match damage {
        Damage::None => return,
        Damage::ReadOnly => {
            let mut permissions = fs::metadata(&paths.credentials).unwrap().permissions();
            permissions.set_readonly(true);
            return fs::set_permissions(&paths.credentials, permissions).unwrap();
        }
        Damage::Foreign => foreign,
        Damage::Broken => format!("{SECRET}\n{foreign}"),
    };
    fs::write(&paths.credentials, content).unwrap();
}

fn config(folder: &Path, during: Damage) -> Config {
    let paths = Paths::new(None, None, folder);
    let seen = paths.clone();
    Config {
        folder: folder.join("paguri"),
        paths,
        program: std::env::current_exe().unwrap(),
        source: Arc::new(move |_, _| {
            // Between the check and the write.
            damage(&seen, during);
            Box::pin(async {
                let value = |name: &str| format!("{SECRET}-{name}").into();
                let ends_at = SystemTime::now() + Duration::from_secs(3600);
                Ok(Keys::new(value("id"), value("key"), value("token"), ends_at).unwrap())
            })
        }),
        sso: common::Aws::new(0, false).sso(),
        saml: common::saml(),
        iam: common::iam(),
        updates: None,
        now: Arc::new(SystemTime::now),
    }
}

/// Runs a start and a stop, and gives everything that was said about them.
async fn run(method: Method, before: Damage, during: Damage, agree: bool) -> String {
    let folder = tempfile::tempdir().unwrap();
    let paths = Paths::new(None, None, folder.path());
    fs::create_dir(folder.path().join(".aws")).unwrap();
    fs::write(&paths.credentials, "").unwrap();
    damage(&paths, before);

    let (commands, runner) = prepare(config(folder.path(), during)).unwrap();
    let runner = tokio::spawn(runner.run());
    let mut events = commands.listen();
    let said = Arc::new(Mutex::new(String::new()));
    let session = add(&commands, &mut events).await;
    commands.send(Command::SetMethod(method));
    start(&commands, session, None);
    loop {
        let event = events.recv().await.unwrap();
        *said.lock().unwrap() += &format!("{event:?}\n");
        match event {
            Event::Failed { error, .. } => {
                *said.lock().unwrap() += &format!("{error}\n");
                break;
            }
            Event::AskToReplace { question, .. } if agree => {
                start(&commands, session, Some(question.agreement));
            }
            Event::AskToReplace { .. } => break,
            Event::Changed(snapshot) if snapshot.sessions[0].1 == State::Active => break,
            _ => {}
        }
    }
    let workspace = folder.path().join("paguri").join("workspace.json");
    *said.lock().unwrap() += &fs::read_to_string(&workspace).unwrap();
    // What a tool is told, for this session and one that is not there.
    for session in [session.number(), 99] {
        let (answer, mut answers) = mpsc::unbounded_channel();
        commands.send(Command::HandOut { session, answer });
        let answer = answers.recv().await.unwrap();
        *said.lock().unwrap() += &format!("{answer:?}\n");
    }
    commands.send(Command::ShutDown);
    runner.await.unwrap();
    while let Ok(event) = events.try_recv() {
        *said.lock().unwrap() += &format!("{event:?}\n");
    }
    #[cfg(windows)]
    {
        let mut permissions = fs::metadata(&paths.credentials).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        fs::set_permissions(&paths.credentials, permissions).unwrap();
    }
    let said = said.lock().unwrap();
    said.clone()
}

async fn add(commands: &Commands, events: &mut mpsc::UnboundedReceiver<Event>) -> SessionId {
    let profile = ProfileName::new("p").unwrap();
    commands.send(Command::AddProfile(profile.clone()));
    commands.send(Command::AddSession {
        alias: "Example Corp".into(),
        kind: SessionKind::IamUser { mfa_device: None },
        profile,
        region: "eu-west-1".into(),
    });
    loop {
        if let Event::Changed(snapshot) = events.recv().await.unwrap()
            && let Some((session, _)) = snapshot.sessions.first()
        {
            return session.id();
        }
    }
}

fn start(
    commands: &Commands,
    session: SessionId,
    agreement: Option<paguri_core::aws_files::Agreement>,
) {
    commands.send(Command::Start { session, agreement });
}

#[tokio::test]
async fn no_key_comes_out() {
    use Damage::{Broken, Foreign, None, ReadOnly};
    for (before, during, agree, expected) in [
        (None, None, false, "Active"),
        (Foreign, None, false, "AskToReplace"),
        (Foreign, None, true, "Active"),
        (None, Foreign, false, "AskToReplace"),
        (Broken, None, false, "NotUnderstood"),
        (None, Broken, false, "NotUnderstood"),
        (ReadOnly, None, false, "NotWritable"),
    ] {
        for method in [Method::CredentialFile, Method::CredentialProcess] {
            // There only the config file is written.
            if matches!(before, ReadOnly) && method == Method::CredentialProcess {
                continue;
            }
            let said = run(method, before, during, agree).await;
            assert!(said.contains(expected), "{expected}: {said}");
            assert!(!said.contains(SECRET), "{said}");
        }
    }
}
