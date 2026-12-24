//! 008, story 4: one copy of Paguri. The other process is this test program again, running one of the
//! ignored tests.

mod common;

use std::fs;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use common::{ORIGINAL, with_active_session};
use paguri_service::instance::{Claim, Instance, claim, keys};
use paguri_service::{Error, Event};
use secrecy::ExposeSecret as _;

const FOLDER: &str = "PAGURI_TEST_FOLDER";

fn first(folder: &Path) -> Instance {
    match claim(&folder.join("paguri")) {
        Ok(Claim::First(instance)) => instance,
        Ok(Claim::Shown) => panic!("another one runs"),
        Err(error) => panic!("{error}"),
    }
}

fn is_shown(folder: &Path) -> bool {
    matches!(claim(&folder.join("paguri")), Ok(Claim::Shown))
}

fn wait_for(path: &Path, child: &mut Child) {
    while !path.exists() {
        assert!(child.try_wait().unwrap().is_none(), "it ended by itself");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn another(folder: &Path) -> Child {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "runs_until_killed", "--ignored"])
        .env(FOLDER, folder)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    wait_for(&folder.join("ready"), &mut child);
    child
}

#[test]
#[ignore = "started by a_second_process_shows_the_first"]
fn runs_until_killed() {
    let folder = std::env::var_os(FOLDER).expect("started by another test");
    let folder = Path::new(&folder);
    let instance = first(folder);
    let (service, mut events) = with_active_session(folder);
    instance.listen(service.commands().clone());
    fs::write(folder.join("ready"), "").unwrap();
    while let Some(event) = events.blocking_recv() {
        if event == Event::Show {
            fs::write(folder.join("shown"), "").unwrap();
        }
    }
}

#[test]
fn a_second_process_shows_the_first() {
    let folder = tempfile::tempdir().unwrap();
    let mut child = another(folder.path());
    let credentials = || fs::read_to_string(folder.path().join(".aws/credentials")).unwrap();
    let with_entry = credentials();
    assert_ne!(with_entry, ORIGINAL);
    assert!(is_shown(folder.path()));
    wait_for(&folder.path().join("shown"), &mut child);
    assert_eq!(credentials(), with_entry, "the entries of the first");

    // The system frees the lock of a process that is killed; its socket is still there.
    child.kill().unwrap();
    child.wait().unwrap();
    let instance = first(folder.path());
    let of_service = tempfile::tempdir().unwrap();
    let (service, _events) = with_active_session(of_service.path());
    instance.listen(service.commands().clone());
    assert!(is_shown(folder.path()));
    service.shut_down();
}

#[test]
fn of_two_at_once_one_is_first() {
    let folder = tempfile::tempdir().unwrap();
    let (service, _events) = with_active_session(folder.path());
    let start = || {
        let (folder, commands) = (folder.path().to_owned(), service.commands().clone());
        std::thread::spawn(move || match claim(&folder.join("paguri")).unwrap() {
            Claim::First(instance) => {
                instance.listen(commands);
                Some(instance)
            }
            Claim::Shown => None,
        })
    };
    let ended = [start(), start()].map(|thread| thread.join().unwrap());
    assert_eq!(ended.iter().flatten().count(), 1);
    service.shut_down();
}

#[test]
fn one_that_ends_makes_room() {
    let folder = tempfile::tempdir().unwrap();
    let instance = first(folder.path());
    let (service, _events) = with_active_session(folder.path());
    instance.listen(service.commands().clone());
    // It does not answer any more, but the process is still there.
    service.shut_down();
    let end = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(1));
        drop(instance);
    });
    first(folder.path());
    end.join().unwrap();
}

#[test]
fn one_that_does_not_answer_is_an_error() {
    let folder = tempfile::tempdir().unwrap();
    let _instance = first(folder.path());
    let start = Instant::now();
    let answer = claim(&folder.path().join("paguri"));
    assert!(matches!(answer, Err(Error::AlreadyRuns)));
    assert!(start.elapsed() >= Duration::from_secs(10));
}

#[cfg(unix)]
#[test]
fn who_says_nothing_or_something_else_holds_up_nobody() {
    use std::io::{Read as _, Write as _};
    use std::os::unix::fs::PermissionsExt as _;
    use std::os::unix::net::UnixStream;

    let folder = tempfile::tempdir().unwrap();
    let instance = first(folder.path());
    let (service, _events) = with_active_session(folder.path());
    instance.listen(service.commands().clone());
    assert!(is_shown(folder.path()));
    let socket = folder.path().join("paguri/paguri.sock");
    let mode = fs::metadata(&socket).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);

    let connect = || {
        let connection = UnixStream::connect(&socket).unwrap();
        let patience = Some(Duration::from_secs(5));
        connection.set_read_timeout(patience).unwrap();
        connection
    };
    let mut others: Vec<_> = (0..5).map(|_| connect()).collect();
    others[0].write_all(b"hello\n").unwrap();
    let start = Instant::now();
    assert!(is_shown(folder.path()));
    assert!(start.elapsed() < Duration::from_secs(1));
    for mut connection in others {
        let mut answer = Vec::new();
        // Closed, or reset because its question was not read whole.
        let _ = connection.read_to_end(&mut answer);
        assert!(answer.is_empty());
    }
    assert!(start.elapsed() < Duration::from_secs(4));
    service.shut_down();
}

// 009

/// The number of the session of `with_active_session`.
const SESSION: u64 = 1;

fn key(folder: &Path, session: u64) -> Result<String, String> {
    let keys = keys(&folder.join("paguri"), session)?;
    let keys: serde_json::Value = serde_json::from_str(keys.expose_secret()).unwrap();
    Ok(keys["AccessKeyId"].as_str().unwrap().into())
}

#[test]
fn another_process_gets_keys() {
    let folder = tempfile::tempdir().unwrap();
    let not_running = "Paguri is not running. Open it and start the session, then try again.";
    assert_eq!(key(folder.path(), SESSION).unwrap_err(), not_running);
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);

    let mut child = another(folder.path());
    assert_eq!(key(folder.path(), SESSION).unwrap(), "ASIA1");
    let why = key(folder.path(), 99).unwrap_err();
    assert!(
        why.starts_with("Paguri does not have this session"),
        "{why}"
    );
    let start = Instant::now();
    std::thread::scope(|scope| {
        let all: Vec<_> = (0..50)
            .map(|_| scope.spawn(|| key(folder.path(), SESSION)))
            .collect();
        for one in all {
            assert_eq!(one.join().unwrap().unwrap(), "ASIA1");
        }
    });
    assert!(start.elapsed() < Duration::from_secs(5));
    #[cfg(windows)]
    {
        fs::write(folder.path().join("paguri/instance.pid"), "1").unwrap();
        let why = key(folder.path(), SESSION).unwrap_err();
        assert!(why.starts_with("Another program answers"), "{why}");
    }
    child.kill().unwrap();
    child.wait().unwrap();
    // Its socket is still there.
    assert_eq!(key(folder.path(), SESSION).unwrap_err(), not_running);
}

#[test]
fn an_app_that_does_not_answer_is_not_one_that_does_not_run() {
    let folder = tempfile::tempdir().unwrap();
    let _instance = first(folder.path());
    let why = key(folder.path(), SESSION).unwrap_err();
    assert!(why.starts_with("Paguri does not answer"), "{why}");
}

#[cfg(unix)]
#[test]
fn a_question_that_is_none_is_closed() {
    use std::io::{Read as _, Write as _};
    use std::os::unix::fs::PermissionsExt as _;
    use std::os::unix::net::UnixStream;

    let folder = tempfile::tempdir().unwrap();
    let instance = first(folder.path());
    let mode = fs::metadata(folder.path().join("paguri")).unwrap();
    assert_eq!(
        mode.permissions().mode() & 0o777,
        0o700,
        "on a new computer"
    );
    let (service, _events) = with_active_session(folder.path());
    instance.listen(service.commands().clone());
    assert_eq!(key(folder.path(), SESSION).unwrap(), "ASIA1");
    let long = format!("keys {}1\n", "0".repeat(100));
    for question in [
        "keys\n",
        "keys \n",
        "keys x\n",
        "keys 1 \n",
        "keys 1",
        &long,
    ] {
        let socket = folder.path().join("paguri/paguri.sock");
        let mut connection = UnixStream::connect(socket).unwrap();
        connection.write_all(question.as_bytes()).unwrap();
        let mut answer = Vec::new();
        // Closed, or reset because its question was not read whole.
        let _ = connection.read_to_end(&mut answer);
        assert!(answer.is_empty(), "{question}");
    }
    service.shut_down();
}
