//! Puts a new Paguri in the place of this one (014, contracts/update.md, Helper). A program cannot
//! replace itself while it runs, so a copy of it does that after it has ended.

use std::fs;
use std::io::{self, ErrorKind, Read as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};

use super::verify;

/// The first argument of the helper.
pub const HELPER: &str = "update-helper";
/// How long a new version is watched, or has to say its version.
const WATCH: Duration = Duration::from_secs(10);
/// So old is `pending.json` only when nobody works on it any more.
const AT_WORK: Duration = Duration::from_secs(120);
const STAGING: &str = ".paguri-update-";

/// Where this Paguri is, if it can replace itself there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Install {
    /// The folder that is replaced.
    pub app: PathBuf,
    /// In that folder.
    pub program: &'static str,
    /// The name of the folder in a package.
    pub packed: &'static str,
    /// What the name of its package ends with.
    pub package: String,
}

impl Install {
    /// None: the person is only told of new versions.
    pub fn find(program: &Path) -> Option<Self> {
        // `~/.local/bin/paguri` is a link.
        let program = fs::canonicalize(program).ok()?;
        let install = Self::at(&program, std::env::consts::OS, std::env::consts::ARCH)?;
        // As for the new version. A disk image and the place where macOS runs an app that was not
        // moved say no.
        let staging = install.staging();
        fs::create_dir(&staging).ok()?;
        fs::remove_dir(staging).ok()?;
        Some(install)
    }

    fn at(path: &Path, os: &str, arch: &str) -> Option<Self> {
        let (program, packed, package) = match os {
            "macos" => (
                "Contents/MacOS/paguri",
                "Paguri.app",
                format!("macos-{arch}.zip"),
            ),
            "linux" => ("bin/paguri", "paguri.app", format!("linux-{arch}.tar.gz")),
            _ => return None,
        };
        let app = path.ancestors().nth(Path::new(program).iter().count())?;
        (path.ends_with(program) && app.extension()? == "app").then(|| Self {
            app: app.into(),
            program,
            packed,
            package,
        })
    }

    /// Of this version.
    pub fn package(&self, version: &str) -> String {
        format!("paguri-{version}-{}", self.package)
    }

    /// Beside the app, so that it is on the same disk.
    fn staging(&self) -> PathBuf {
        let name = format!("{STAGING}{}", std::process::id());
        self.app.with_file_name(name)
    }
}

/// One sentence that says why there is no update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub why: String,
    /// It would fail again.
    pub lasting: bool,
}

impl Failure {
    pub fn lasting(why: impl Into<String>) -> Self {
        let (why, lasting) = (why.into(), true);
        Self { why, lasting }
    }

    pub fn passing(why: impl Into<String>) -> Self {
        let (why, lasting) = (why.into(), false);
        Self { why, lasting }
    }

    fn not_written(error: &io::Error) -> Self {
        Self::passing(format!("Its files could not be written: {}.", error.kind()))
    }
}

/// A package that was checked.
#[derive(Debug, Clone)]
pub struct Ready {
    pub version: String,
    pub package: PathBuf,
    pub hash: String,
}

/// `pending.json`: what the helper has to do.
#[derive(Serialize, Deserialize)]
struct Pending {
    version: String,
    restart: bool,
    app: PathBuf,
    program: PathBuf,
    new: PathBuf,
}

/// `result.json`: what went wrong.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failed {
    pub version: String,
    pub why: String,
    /// The system did not let Paguri replace itself, which says nothing about the version.
    pub refused: bool,
}

fn pending_file(folder: &Path) -> PathBuf {
    folder.join("pending.json")
}

fn result_file(folder: &Path) -> PathBuf {
    folder.join("result.json")
}

fn previous(app: &Path) -> PathBuf {
    let mut name = app.as_os_str().to_owned();
    name.push(".previous");
    name.into()
}

/// Unpacks it beside the app and starts the helper, which waits until this process has ended.
/// `folder`: that of updates. `program`: the one that runs.
pub fn hand_over(
    folder: &Path,
    program: &Path,
    install: &Install,
    ready: &Ready,
    restart: bool,
) -> Result<(), Failure> {
    let staging = install.staging();
    let started = unpack(install, ready, &staging).and_then(|new| {
        let pending = Pending {
            version: ready.version.clone(),
            restart,
            app: install.app.clone(),
            program: install.program.into(),
            new,
        };
        start_helper(folder, program, &pending).map_err(|e| Failure::not_written(&e))
    });
    if started.is_err() {
        let _ = fs::remove_dir_all(staging);
    }
    started
}

fn unpack(install: &Install, ready: &Ready, staging: &Path) -> Result<PathBuf, Failure> {
    let not_written = |e: io::Error| Failure::not_written(&e);
    // It has lain there since it was checked.
    if verify::hash(&ready.package).map_err(not_written)? != ready.hash {
        return Err(Failure::passing("Its file was changed."));
    }
    let _ = fs::remove_dir_all(staging);
    fs::create_dir(staging).map_err(not_written)?;
    let mut command = if ready.package.extension().is_some_and(|e| e == "zip") {
        let mut ditto = Command::new("/usr/bin/ditto");
        ditto.args(["-x", "-k"]).arg(&ready.package).arg(staging);
        ditto
    } else {
        let mut tar = Command::new("tar");
        tar.arg("-xzf").arg(&ready.package).arg("-C").arg(staging);
        tar
    };
    let unpacked = quiet(&mut command).status().map_err(not_written)?;
    if !unpacked.success() {
        return Err(Failure::passing("Its package could not be unpacked."));
    }
    let new = staging.join(install.packed);
    let said = version_of(&new.join(install.program), WATCH);
    if said != Some(format!("paguri {}", ready.version)) {
        return Err(Failure::lasting("The new version does not run here."));
    }
    Ok(new)
}

fn quiet(command: &mut Command) -> &mut Command {
    let command = command.stdin(Stdio::null()).stdout(Stdio::null());
    command.stderr(Stdio::null())
}

/// What `--version` says.
fn version_of(program: &Path, wait: Duration) -> Option<String> {
    let mut command = Command::new(program);
    let command = quiet(command.arg("--version")).stdout(Stdio::piped());
    let mut child = command.spawn().ok()?;
    if !ends(&mut child, wait)?.success() {
        return None;
    }
    let mut said = String::new();
    child.stdout?.read_to_string(&mut said).ok()?;
    Some(said.trim().to_owned())
}

/// None if it still runs after `wait`; for `--version` that is a failure, and it is ended.
fn ends(child: &mut Child, wait: Duration) -> Option<std::process::ExitStatus> {
    let until = Instant::now() + wait;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                return None;
            }
        }
    }
}

fn start_helper(folder: &Path, program: &Path, pending: &Pending) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let helper = folder.join("helper");
    // Not written over: it may still run.
    let _ = fs::remove_file(&helper);
    fs::copy(program, &helper)?;
    let file = pending_file(folder);
    fs::write(&file, serde_json::to_vec(pending)?)?;
    let mut command = Command::new(helper);
    let command = quiet(command.arg(HELPER).arg(file)).stdin(Stdio::piped());
    // Its input ends when this process does, in whatever way.
    std::mem::forget(command.spawn()?);
    Ok(())
}

/// The helper, for the whole life of its process.
pub fn help(pending: &Path) {
    let _ = io::stdin().read_to_end(&mut Vec::new());
    finish(pending, WATCH);
}

fn finish(file: &Path, watch: Duration) {
    let folder = file.parent().unwrap_or(Path::new(""));
    let pending = fs::read(file).ok();
    let pending = pending.and_then(|p| serde_json::from_slice::<Pending>(&p).ok());
    if let Some(pending) = pending {
        replace(&pending, folder, watch);
    }
    let _ = fs::remove_file(folder.join("helper"));
    let _ = fs::remove_file(file);
}

fn replace(pending: &Pending, folder: &Path, watch: Duration) {
    let Pending { app, new, .. } = pending;
    let previous = previous(app);
    let start = || quiet(&mut Command::new(app.join(&pending.program))).spawn();
    let failed = |why: String, refused| {
        let version = pending.version.clone();
        let failed = Failed {
            version,
            why,
            refused,
        };
        // Before the old one starts and reads it.
        let _ = serde_json::to_vec(&failed).map(|f| fs::write(result_file(folder), f));
        if pending.restart {
            let _ = start();
        }
    };
    let _ = fs::remove_dir_all(&previous);
    let swapped = fs::rename(app, &previous).and_then(|()| {
        let moved = fs::rename(new, app);
        moved.inspect_err(|_| drop(fs::rename(&previous, app)))
    });
    if let Some(staging) = new.parent() {
        let _ = fs::remove_dir_all(staging);
    }
    if let Err(error) = swapped {
        let refused = error.kind() == ErrorKind::PermissionDenied;
        let why = match refused {
            true if cfg!(target_os = "macos") => {
                "macOS did not allow it. Allow Paguri in System Settings, Privacy & Security, App \
                 Management, or get it from the page."
                    .into()
            }
            _ => format!("The app could not be replaced: {}.", error.kind()),
        };
        return failed(why, refused);
    }
    if pending.restart && !runs(start(), watch) {
        let _ = fs::remove_dir_all(app);
        let _ = fs::rename(&previous, app);
        return failed(
            "It did not start, so the version before it is back.".into(),
            false,
        );
    }
    let _ = fs::remove_dir_all(previous);
}

/// Whether it goes on for this time, or was ended by the person.
fn runs(app: io::Result<Child>, watch: Duration) -> bool {
    let Ok(mut app) = app else {
        return false;
    };
    let until = Instant::now() + watch;
    while Instant::now() < until {
        match app.try_wait() {
            Ok(Some(status)) => return status.success(),
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    true
}

/// At the start: removes what updates left, and says what the last one could not do.
pub fn clean_up(folder: &Path, install: Option<&Install>) -> Option<Failed> {
    let result = fs::read(result_file(folder)).ok();
    let failed = result.and_then(|r| serde_json::from_slice(&r).ok());
    let _ = fs::remove_file(result_file(folder));
    let _ = fs::remove_dir_all(files(folder));
    let written = fs::metadata(pending_file(folder)).and_then(|m| m.modified());
    let age = written.map(|w| SystemTime::now().duration_since(w).unwrap_or_default());
    // This may be the new version that the helper watches.
    if age.is_ok_and(|age| age < AT_WORK) {
        return failed;
    }
    let _ = fs::remove_dir_all(folder);
    if let Some(install) = install {
        let _ = fs::remove_dir_all(previous(&install.app));
        let beside = install.app.parent().map(fs::read_dir);
        for entry in beside.into_iter().flatten().flatten().flatten() {
            if entry.file_name().to_string_lossy().starts_with(STAGING) {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
    failed
}

/// Where downloads are.
pub fn files(folder: &Path) -> PathBuf {
    folder.join("files")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_app_of_its_own_is_replaced() {
        for (path, os, app) in [
            (
                "/Applications/Paguri.app/Contents/MacOS/paguri",
                "macos",
                Some("/Applications/Paguri.app"),
            ),
            (
                "/home/a/.local/paguri.app/bin/paguri",
                "linux",
                Some("/home/a/.local/paguri.app"),
            ),
            ("/usr/bin/paguri", "linux", None),
            ("/src/target/release/paguri", "linux", None),
            ("/src/target/release/paguri", "macos", None),
            ("/a/paguri.app/bin/paguri", "windows", None),
        ] {
            let found = Install::at(Path::new(path), os, "x86_64");
            assert_eq!(found.map(|i| i.app), app.map(PathBuf::from), "{path} {os}");
        }
        let app = Path::new("/a/paguri.app/bin/paguri");
        let install = Install::at(app, "linux", "x86_64").unwrap();
        assert_eq!(install.package("0.2.0"), "paguri-0.2.0-linux-x86_64.tar.gz");
    }

    #[cfg(unix)]
    mod unix {
        use super::*;
        use crate::updates::verify::hash;
        use std::os::unix::fs::PermissionsExt as _;

        /// An app is a script that writes its name to `started`.
        struct Disk {
            root: tempfile::TempDir,
        }

        impl Disk {
            fn new() -> Self {
                let root = tempfile::tempdir().unwrap();
                let disk = Self { root };
                disk.app("paguri.app", "echo old >> \"ROOT/started\"");
                fs::create_dir(disk.folder()).unwrap();
                disk
            }

            fn path(&self, name: &str) -> PathBuf {
                self.root.path().join(name)
            }

            fn folder(&self) -> PathBuf {
                self.path("update")
            }

            fn app(&self, at: &str, script: &str) {
                let program = self.path(at).join("bin/paguri");
                fs::create_dir_all(program.parent().unwrap()).unwrap();
                let script = script.replace("ROOT", &self.root.path().to_string_lossy());
                // Not written by this process: Linux runs no file that is open for writing, also in
                // a child that another test starts at this moment.
                let write = "printf '#!/bin/sh\\n%s\\n' \"$1\" > \"$2\" && chmod 755 \"$2\"";
                let mut sh = Command::new("sh");
                sh.args(["-c", write, "sh", &script]).arg(program);
                assert!(sh.status().unwrap().success());
            }

            fn install(&self) -> Install {
                Install {
                    app: self.path("paguri.app"),
                    program: "bin/paguri",
                    packed: "paguri.app",
                    package: "linux-x86_64.tar.gz".into(),
                }
            }

            /// Lets the helper put this in place.
            fn finish(&self, restart: bool, script: &str) -> Option<Failed> {
                self.app(".paguri-update-1/paguri.app", script);
                self.finish_with(restart)
            }

            fn finish_with(&self, restart: bool) -> Option<Failed> {
                let pending = Pending {
                    version: "0.2.0".into(),
                    restart,
                    app: self.path("paguri.app"),
                    program: "bin/paguri".into(),
                    new: self.path(".paguri-update-1/paguri.app"),
                };
                let file = pending_file(&self.folder());
                fs::write(&file, serde_json::to_vec(&pending).unwrap()).unwrap();
                finish(&file, Duration::from_millis(1500));
                assert!(!file.exists());
                clean_up(&self.folder(), None)
            }

            fn is_new(&self) -> bool {
                let program = fs::read_to_string(self.path("paguri.app/bin/paguri")).unwrap();
                !program.contains("echo old")
            }

            fn beside(&self) -> Vec<String> {
                let entries = fs::read_dir(self.root.path()).unwrap();
                let names = entries.map(|e| e.unwrap().file_name().into_string().unwrap());
                let mut names: Vec<_> = names.filter(|n| n != "started").collect();
                names.sort();
                names
            }

            /// What was started; the old one a moment later.
            fn started(&self, expected: &str) {
                let until = Instant::now() + Duration::from_secs(5);
                let read = || fs::read_to_string(self.path("started")).unwrap_or_default();
                while read() != expected && Instant::now() < until {
                    std::thread::sleep(Duration::from_millis(20));
                }
                assert_eq!(read(), expected);
            }
        }

        const RUNS: &str = "echo new >> \"ROOT/started\"; sleep 3";
        const ENDS: &str = "echo new >> \"ROOT/started\"";
        const FAILS: &str = "echo new >> \"ROOT/started\"; exit 3";

        #[test]
        fn a_new_version_that_runs_stays() {
            for script in [RUNS, ENDS] {
                let disk = Disk::new();
                assert_eq!(disk.finish(true, script), None);
                assert!(disk.is_new());
                assert_eq!(disk.beside(), ["paguri.app"]);
                disk.started("new\n");
            }
        }

        #[test]
        fn one_that_fails_goes_and_the_old_one_starts() {
            let disk = Disk::new();
            let failed = disk.finish(true, FAILS).unwrap();
            assert!(!failed.refused);
            assert_eq!(failed.version, "0.2.0");
            assert!(failed.why.starts_with("It did not start"));
            assert!(!disk.is_new());
            assert_eq!(disk.beside(), ["paguri.app"]);
            disk.started("new\nold\n");
        }

        #[test]
        fn after_quit_nothing_starts() {
            let disk = Disk::new();
            assert_eq!(disk.finish(false, FAILS), None);
            assert!(disk.is_new());
            assert_eq!(disk.beside(), ["paguri.app"]);
            assert!(!disk.path("started").exists());
        }

        #[test]
        fn a_step_that_fails_is_undone() {
            let disk = Disk::new();
            // There is no new one.
            let failed = disk.finish_with(true).unwrap();
            assert!(!failed.refused);
            assert!(!disk.is_new());
            disk.started("old\n");
        }

        #[test]
        fn a_refusal_is_told_apart() {
            let disk = Disk::new();
            disk.app(".paguri-update-1/paguri.app", RUNS);
            let mode = |mode| {
                let mode = fs::Permissions::from_mode(mode);
                fs::set_permissions(disk.root.path(), mode).unwrap();
            };
            mode(0o555);
            // Root may do everything.
            let refuses = fs::write(disk.path("x"), "").is_err();
            let failed = refuses.then(|| disk.finish_with(false).unwrap());
            mode(0o755);
            assert!(failed.is_none_or(|f| f.refused));
            assert!(!refuses || !disk.is_new());
        }

        /// A package with this program.
        fn package(disk: &Disk, script: &str) -> Ready {
            disk.app("packed/paguri.app", script);
            let package = disk.path("package.tar.gz");
            let mut tar = Command::new("tar");
            tar.arg("-czf").arg(&package).arg("-C");
            tar.arg(disk.path("packed")).arg("paguri.app");
            assert!(tar.status().unwrap().success());
            Ready {
                version: "0.2.0".into(),
                hash: hash(&package).unwrap(),
                package,
            }
        }

        #[test]
        fn only_what_says_its_version_is_handed_over() {
            let disk = Disk::new();
            let staging = disk.install().staging();
            let unpack = |ready: &Ready| unpack(&disk.install(), ready, &staging);
            let good = package(&disk, "echo paguri 0.2.0");
            let new = unpack(&good).unwrap();
            assert!(new.join("bin/paguri").exists());

            let changed = Ready {
                hash: "0".repeat(64),
                ..good
            };
            assert!(!unpack(&changed).unwrap_err().lasting);
            for script in ["echo paguri 0.1.0", "echo paguri 0.2.0; exit 1"] {
                assert!(unpack(&package(&disk, script)).unwrap_err().lasting);
            }
            // Nothing stays beside the app.
            let bad = package(&disk, "exit 1");
            let program = disk.path("paguri.app/bin/paguri");
            let error = hand_over(&disk.folder(), &program, &disk.install(), &bad, true);
            assert!(error.is_err());
            assert!(!staging.exists());
            assert!(!pending_file(&disk.folder()).exists());
        }

        #[test]
        fn a_later_start_removes_what_was_left() {
            let disk = Disk::new();
            disk.app(".paguri-update-1/paguri.app", RUNS);
            disk.app("paguri.app.previous", RUNS);
            let file = pending_file(&disk.folder());
            fs::write(&file, "{}").unwrap();
            clean_up(&disk.folder(), Some(&disk.install()));
            assert_eq!(disk.beside().len(), 4, "the helper is at work");
            let old = SystemTime::now() - Duration::from_secs(180);
            let file = fs::File::options().write(true).open(file).unwrap();
            file.set_modified(old).unwrap();
            clean_up(&disk.folder(), Some(&disk.install()));
            assert_eq!(disk.beside(), ["paguri.app"]);
        }
    }
}
