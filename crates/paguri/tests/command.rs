//! 009: `paguri session generate` without an app that runs.

use std::path::Path;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

fn paguri(home: &Path, arguments: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_paguri"));
    command.args(arguments);
    // Every place that decides where the data is.
    for name in ["HOME", "USERPROFILE", "APPDATA", "XDG_CONFIG_HOME"] {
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
