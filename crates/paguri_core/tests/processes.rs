//! SC-002 and SC-003: several processes, and one that is killed. The other process is this test
//! program again, running one of the ignored tests.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

use paguri_core::aws_files::{Entry, Paths, Put, Renewed, clean_up, put, remove, renew};
use paguri_core::keys::Keys;
use paguri_core::profile::ProfileName;
use paguri_core::workspace::Store;
use paguri_core::{Error, Result};

const FOLDER: &str = "PAGURI_TEST_FOLDER";
const PROFILE: &str = "PAGURI_TEST_PROFILE";
const ORIGINAL: &str = "# mine\n[q]\na = b";

fn keys(n: u32) -> Keys {
    // Long, so that a file written in part would show.
    let value = |name: &str| format!("{name}{n}-{}", "x".repeat(2000)).into();
    Keys::new(value("ASIA"), value("s"), value("t"), SystemTime::now()).unwrap()
}

fn again(test: &str, folder: &Path, profile: &str) -> Child {
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--ignored", "--nocapture"])
        .env(FOLDER, folder)
        .env(PROFILE, profile)
        .stdout(Stdio::null())
        .spawn()
        .unwrap()
}

/// What the other process works on.
fn given() -> (PathBuf, ProfileName) {
    let folder = std::env::var_os(FOLDER).expect("started by another test");
    let profile = std::env::var(PROFILE).unwrap();
    (folder.into(), ProfileName::new(profile).unwrap())
}

fn open(folder: &Path) -> (Store, Paths) {
    let store = Store::open(folder.join("paguri")).unwrap();
    (store, Paths::new(None, None, folder))
}

fn folder() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    fs::create_dir(folder.path().join(".aws")).unwrap();
    fs::write(folder.path().join(".aws/credentials"), ORIGINAL).unwrap();
    folder
}

#[test]
fn two_processes_lose_no_change() {
    let folder = folder();
    let children = ["one", "two"].map(|p| again("writes_500_times", folder.path(), p));
    // Both, before a failure removes the folder.
    let ended = children.map(|mut child| child.wait().unwrap().success());
    assert_eq!(ended, [true, true]);
    let credentials = fs::read_to_string(folder.path().join(".aws/credentials")).unwrap();
    assert_eq!(credentials, ORIGINAL);
}

/// Each time, what this process wrote last must still be there.
#[test]
#[ignore = "started by two_processes_lose_no_change"]
fn writes_500_times() {
    let (folder, profile) = given();
    let (mut store, paths) = open(&folder);
    let written = patiently(|| {
        put(
            &mut store,
            &paths,
            &profile,
            Entry::Keys(&keys(0)),
            "eu-west-1",
            None,
        )
    });
    assert_eq!(written, Put::Written);
    for n in 1..499 {
        let renewed = patiently(|| renew(&mut store, &paths, &profile, &keys(n)));
        assert_eq!(renewed, Renewed::Written, "lost at {n}");
    }
    patiently(|| remove(&mut store, &profile));
}

/// The lock may be busy for longer than the app waits: that is an error, but no lost change.
/// Any other file in use would mean that the lock keeps nobody out.
fn patiently<T>(mut write: impl FnMut() -> Result<T>) -> T {
    loop {
        match write() {
            Err(Error::InUse { path }) if path.ends_with("aws-files.lock") => {}
            result => return result.unwrap(),
        }
    }
}

#[test]
fn a_killed_process_leaves_a_whole_file() {
    let folder = folder();
    let credentials = folder.path().join(".aws/credentials");
    // How long the first writes take differs a lot between computers.
    let (mut store, paths) = open(folder.path());
    let profile = ProfileName::new("p").unwrap();
    let start = Instant::now();
    put(
        &mut store,
        &paths,
        &profile,
        Entry::Keys(&keys(0)),
        "eu-west-1",
        None,
    )
    .unwrap();
    renew(&mut store, &paths, &profile, &keys(1)).unwrap();
    remove(&mut store, &profile).unwrap();
    let writes = start.elapsed();

    let mut with_entry = 0;
    for round in 0..60 {
        let ready = folder.path().join("ready");
        let _ = fs::remove_file(&ready);
        let mut child = again("writes_until_killed", folder.path(), "p");
        while !ready.exists() {
            assert!(child.try_wait().unwrap().is_none(), "it ended by itself");
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(writes * 2 * round / 60);
        child.kill().unwrap();
        child.wait().unwrap();

        let content = fs::read_to_string(&credentials).unwrap();
        if content != ORIGINAL {
            with_entry += 1;
            let entry = content.strip_prefix(ORIGINAL).expect("the original");
            let lines: Vec<_> = entry.lines().collect();
            assert_eq!(lines[..2], ["", "[p]"]);
            assert_eq!(lines.len(), 6, "a whole entry");
            assert_eq!(lines[5], "region = eu-west-1");
            assert!(lines[2..5].iter().all(|l| l.len() > 2000));
        }

        let (mut store, paths) = open(folder.path());
        assert_eq!(clean_up(&mut store, &paths).unwrap(), []);
        assert_eq!(fs::read_to_string(&credentials).unwrap(), ORIGINAL);
        for kept in [".aws", "paguri"] {
            for entry in fs::read_dir(folder.path().join(kept)).unwrap() {
                let name = entry.unwrap().file_name().into_string().unwrap();
                assert!(!name.starts_with(".paguri-"), "{name}");
            }
        }
    }
    assert!(with_entry > 0, "never killed with an entry in the file");
}

#[test]
#[ignore = "started by a_killed_process_leaves_a_whole_file"]
fn writes_until_killed() {
    let (folder, profile) = given();
    let (mut store, paths) = open(&folder);
    fs::write(folder.join("ready"), "").unwrap();
    let mut n = 0;
    loop {
        put(
            &mut store,
            &paths,
            &profile,
            Entry::Keys(&keys(n)),
            "eu-west-1",
            None,
        )
        .unwrap();
        renew(&mut store, &paths, &profile, &keys(n + 1)).unwrap();
        if n % 3 == 0 {
            remove(&mut store, &profile).unwrap();
        }
        n += 1;
    }
}

/// The same for the entry in the config file (009).
#[test]
fn a_killed_process_leaves_a_whole_config_file() {
    const CONFIG: &str = "[profile p]\noutput = json";
    let folder = folder();
    let path = folder.path().join(".aws/config");
    fs::write(&path, CONFIG).unwrap();
    let mut with_entry = 0;
    for round in 0..12 {
        let ready = folder.path().join("ready");
        let _ = fs::remove_file(&ready);
        let mut child = again("writes_commands_until_killed", folder.path(), "p");
        while !ready.exists() {
            assert!(child.try_wait().unwrap().is_none(), "it ended by itself");
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(Duration::from_millis(8 * round));
        child.kill().unwrap();
        child.wait().unwrap();

        let content = fs::read_to_string(&path).unwrap();
        if content != CONFIG {
            with_entry += 1;
            let lines: Vec<_> = content.lines().collect();
            assert!(lines[1].starts_with("credential_process = /x session generate "));
            assert_eq!(
                [lines[0], lines[2], lines[3]],
                ["[profile p]", "region = eu-west-1", "output = json"]
            );
        }
        let (mut store, paths) = open(folder.path());
        assert_eq!(clean_up(&mut store, &paths).unwrap(), []);
        assert_eq!(fs::read_to_string(&path).unwrap(), CONFIG);
    }
    assert!(with_entry > 0, "never killed with an entry in the file");
}

#[test]
#[ignore = "started by a_killed_process_leaves_a_whole_config_file"]
fn writes_commands_until_killed() {
    let (folder, profile) = given();
    let (mut store, paths) = open(&folder);
    fs::write(folder.join("ready"), "").unwrap();
    let mut n = 0;
    loop {
        let command = format!("/x session generate {n}");
        let entry = Entry::Command(&command);
        put(&mut store, &paths, &profile, entry, "eu-west-1", None).unwrap();
        if n % 3 == 0 {
            remove(&mut store, &profile).unwrap();
        }
        n += 1;
    }
}
