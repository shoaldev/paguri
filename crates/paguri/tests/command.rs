//! 009: `paguri session generate` without an app that runs. 011: `erase` and `--version`.

use std::path::Path;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

fn paguri(home: &Path, arguments: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_paguri"));
    command.args(arguments);
    // Every place that decides where the data is.
    for name in ["HOME", "USERPROFILE", "LOCALAPPDATA", "XDG_CONFIG_HOME"] {
        command.env(name, home);
    }
    command.output().unwrap()
}

fn fails_with(arguments: &[&str], sentence: &str) {
    let home = tempfile::tempdir().unwrap();
    let start = Instant::now();
    let output = paguri(home.path(), arguments);
    assert!(start.elapsed() < Duration::from_secs(10));
    assert_eq!(output.status.code(), Some(1), "{arguments:?}");
    assert!(output.stdout.is_empty());
    let said = String::from_utf8(output.stderr).unwrap();
    assert_eq!(said, format!("{sentence}\n"));
    let made = std::fs::read_dir(home.path()).unwrap().count();
    assert_eq!(made, 0, "it makes nothing");
}

#[test]
fn says_that_paguri_does_not_run() {
    fails_with(
        &["session", "generate", "1"],
        "Paguri is not running. Open it and start the session, then try again.",
    );
}

#[test]
fn says_how_it_is_used_and_opens_nothing() {
    for arguments in [
        &["session"][..],
        &["session", "generate"],
        &["session", "generate", "p"],
        &["session", "generate", "-1"],
        &["session", "generate", "1", "2"],
        &["session", "start", "1"],
    ] {
        fails_with(arguments, "Use: paguri session generate <number>");
    }
}

#[test]
fn says_its_version() {
    let home = tempfile::tempdir().unwrap();
    let output = paguri(home.path(), &["--version"]);
    assert!(output.status.success());
    let expected = concat!("paguri ", env!("CARGO_PKG_VERSION"), "\n");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
}

#[test]
fn erases_only_when_it_is_meant() {
    let sentence = "This stops every session and removes the logins, access keys, sessions and \
                    settings of Paguri from this computer. Copies of your AWS files stay. If you \
                    want that, use: paguri erase --yes";
    fails_with(&["erase"], sentence);
    fails_with(&["erase", "--yes", "x"], sentence);
    // Nothing is there, so the keychain is not asked.
    let home = tempfile::tempdir().unwrap();
    let output = paguri(home.path(), &["erase", "--yes"]);
    assert!(output.status.success());
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
}
