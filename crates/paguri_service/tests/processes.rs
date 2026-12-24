//! 008, story 4: however Paguri ends, its entries go. The other process is this test program again,
//! running one of the ignored tests.

mod common;

use std::fs;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use common::{ORIGINAL, with_active_session};

fn credentials(folder: &Path) -> String {
    fs::read_to_string(folder.join(".aws/credentials")).unwrap()
}

/// The keychain of this service never answers.
#[test]
fn the_end_does_not_wait_for_the_keychain() {
    let folder = tempfile::tempdir().unwrap();
    let (service, _events) = with_active_session(folder.path());
    assert_ne!(credentials(folder.path()), ORIGINAL);
    let (done, ended) = mpsc::channel();
    std::thread::spawn(move || {
        service.shut_down();
        done.send(()).unwrap();
    });
    ended.recv_timeout(Duration::from_secs(5)).expect("its end");
    assert_eq!(credentials(folder.path()), ORIGINAL);
}

#[cfg(unix)]
mod signals {
    use std::process::{Command, Stdio};
    use std::time::Instant;

    use super::*;

    const FOLDER: &str = "PAGURI_TEST_FOLDER";

    #[test]
    fn a_signal_leaves_the_file_as_it_was() {
        for signal in ["-TERM", "-INT", "-HUP"] {
            let folder = tempfile::tempdir().unwrap();
            let mut child = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "signals::runs_until_a_signal", "--ignored"])
                .env(FOLDER, folder.path())
                .stdout(Stdio::null())
                .spawn()
                .unwrap();
            while !folder.path().join("ready").exists() {
                assert!(child.try_wait().unwrap().is_none(), "it ended by itself");
                std::thread::sleep(Duration::from_millis(5));
            }
            assert_ne!(credentials(folder.path()), ORIGINAL);
            let pid = child.id().to_string();
            let sent = Command::new("kill").args([signal, &pid]).status();
            assert!(sent.unwrap().success());
            let start = Instant::now();
            let ended = loop {
                if let Some(ended) = child.try_wait().unwrap() {
                    break ended;
                }
                if start.elapsed() > Duration::from_secs(10) {
                    child.kill().unwrap();
                    panic!("{signal} did not end it");
                }
                std::thread::sleep(Duration::from_millis(5));
            };
            assert!(ended.success(), "{signal}: {ended}");
            assert_eq!(credentials(folder.path()), ORIGINAL, "{signal}");
        }
    }

    /// As the app does: the end of the events is its end.
    #[test]
    #[ignore = "started by a_signal_leaves_the_file_as_it_was"]
    fn runs_until_a_signal() {
        let folder = std::env::var_os(FOLDER).expect("started by another test");
        let (service, mut events) = with_active_session(folder.as_ref());
        fs::write(Path::new(&folder).join("ready"), "").unwrap();
        while events.blocking_recv().is_some() {}
        service.shut_down();
    }
}
