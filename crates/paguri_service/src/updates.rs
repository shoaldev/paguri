//! Finds a newer Paguri, gets it and puts it in place (011, research R6; 014).

mod install;
mod verify;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use paguri_aws::{Client, Release};
use semver::Version;

use crate::Event;
use crate::integrations::{Answer, Task};
use crate::sessions::Runner;

pub(crate) use install::{Failure, Ready};
pub use install::{HELPER, Install, help};

const BETWEEN: Duration = Duration::from_secs(24 * 3600);
const AFTER_A_FAILURE: Duration = Duration::from_secs(3600);

/// Signs the releases.
const KEY: &str = include_str!("../../../assets/release/paguri.pub");
const LIST: &str = "SHA256SUMS.txt";
const SIGNATURE: &str = "SHA256SUMS.txt.minisig";
const LONGEST_LIST: u64 = 64 * 1024;
const LONGEST_PACKAGE: u64 = 1 << 30;

/// Who is asked, and for which version.
#[derive(Clone)]
pub struct Updates {
    pub running: Version,
    pub client: Arc<Client>,
    /// None: the person is only told.
    pub install: Option<Install>,
    /// The text of a `.pub` file of minisign.
    pub key: &'static str,
}

impl Updates {
    pub fn new(running: &str, client: Client, program: &Path) -> Option<Self> {
        Some(Self {
            running: Version::parse(running).ok()?,
            client: Arc::new(client),
            install: Install::find(program),
            key: KEY,
        })
    }
}

/// The page where a person gets it.
pub fn release_page(version: &Version) -> String {
    format!("https://github.com/shoaldev/paguri/releases/tag/v{version}")
}

/// A Paguri that is newer than this one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Newer {
    pub version: Version,
    pub stage: Stage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stage {
    /// The person can get it from its page.
    Out,
    /// Paguri can get it when the person wants.
    Offered,
    Downloading,
    /// Checked. A restart or the next Quit puts it in place.
    Ready,
    /// One sentence that says why.
    Failed(String),
}

/// What came of the last look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Check {
    #[default]
    Never,
    Asking,
    Failed,
    Done(SystemTime),
}

/// What the window shows of all this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Versions {
    /// Once GitHub told.
    pub newer: Option<Newer>,
    /// None: this build asks nobody.
    pub check: Option<Check>,
    /// Else the person is only told of new versions.
    pub installs_itself: bool,
}

#[derive(Default)]
pub(crate) struct Look {
    /// None: now.
    next: Option<SystemTime>,
    asking: Option<Task>,
    downloading: Option<Task>,
    check: Check,
    newer: Option<Newer>,
    ready: Option<Ready>,
    /// The system did not let Paguri replace itself, so until the next start it only tells.
    refused: bool,
    /// Of the last update, until somebody listens.
    pub(crate) said: Option<Event>,
    /// The helper waits for the end of this process.
    handed_over: bool,
}

/// Whoever has a finished version is told of finished ones only. With the names of its files.
fn newest(running: &Version, releases: Vec<Release>) -> Option<(Version, Vec<String>)> {
    let releases = releases.into_iter();
    let versions = releases.filter_map(|r| Some((r.tag.strip_prefix('v')?.parse().ok()?, r.files)));
    let for_them = |v: &Version| v.pre.is_empty() || !running.pre.is_empty();
    let versions = versions.filter(|(v, _)| for_them(v) && v > running);
    versions.max_by(|(a, _), (b, _)| a.cmp(b))
}

/// Gets and checks the package of this version. The big file comes last.
async fn fetch(
    updates: Updates,
    install: Install,
    version: String,
    files: PathBuf,
) -> Result<Ready, Failure> {
    let not_kept = |_| Failure::passing("Its files could not be written.");
    let not_got = |_| Failure::passing("The download did not finish.");
    let (client, tag) = (&updates.client, format!("v{version}"));
    let _ = fs::remove_dir_all(&files);
    fs::create_dir_all(&files).map_err(not_kept)?;
    let (list, signature) = (files.join(LIST), files.join(SIGNATURE));
    let got = client.download(&tag, LIST, &list, LONGEST_LIST).await;
    got.map_err(not_got)?;
    let got = client.download(&tag, SIGNATURE, &signature, LONGEST_LIST);
    got.await.map_err(not_got)?;

    // What is no text is not signed either.
    let list = fs::read_to_string(list).unwrap_or_default();
    let signature = fs::read_to_string(signature).unwrap_or_default();
    let name = install.package(&version);
    let hash = verify::hash_of(&name, &list, &signature, updates.key, &version);
    let hash = hash.map_err(Failure::lasting)?;

    let package = files.join(&name);
    let got = client
        .download(&tag, &name, &package, LONGEST_PACKAGE)
        .await;
    got.map_err(not_got)?;
    if verify::hash(&package).map_err(not_kept)? != hash {
        return Err(Failure::passing(
            "Its file is not the one that was published.",
        ));
    }
    Ok(Ready {
        version,
        package,
        hash,
    })
}

impl Runner {
    /// Before the first look: what the last update left and said.
    pub(crate) fn read_last_update(&mut self) {
        let Some(updates) = &self.config.updates else {
            return;
        };
        let failed = install::clean_up(&self.updates_folder(), updates.install.as_ref());
        let Some(failed) = failed else {
            return;
        };
        let Ok(version) = failed.version.parse() else {
            return;
        };
        self.look.refused = failed.refused;
        self.look.newer = Some(Newer {
            version,
            stage: Stage::Ready,
        });
        self.update_failed(Failure {
            why: failed.why,
            lasting: !failed.refused,
        });
    }

    fn updates_folder(&self) -> PathBuf {
        self.config.folder.join("update")
    }

    pub(crate) fn versions(&self) -> Versions {
        let updates = self.config.updates.as_ref();
        Versions {
            newer: self.look.newer.clone(),
            check: updates.map(|_| self.look.check),
            installs_itself: updates.is_some_and(|u| u.install.is_some()),
        }
    }

    pub(crate) fn look_for_a_version(&mut self) {
        let now = (self.config.now)();
        // Also after somebody set the clock back.
        let waits = |next| now < next && next <= now + BETWEEN;
        if self.store.workspace().looks_for_versions() && !self.look.next.is_some_and(waits) {
            self.check_for_versions();
        }
    }

    pub(crate) fn check_for_versions(&mut self) {
        let Some(updates) = &self.config.updates else {
            return;
        };
        if self.look.asking.is_some() || self.look.downloading.is_some() {
            return;
        }
        let client = updates.client.clone();
        let task = self.spawn(async move { Answer::Releases(client.releases().await.ok()) });
        self.look.asking = Some(task);
        self.look.check = Check::Asking;
    }

    /// None: it failed, which only Options says.
    pub(crate) fn releases_came(&mut self, releases: Option<Vec<Release>>) {
        let Some(updates) = &self.config.updates else {
            return;
        };
        // Turned off meanwhile.
        if self.look.asking.take().is_none() {
            return;
        }
        let now = (self.config.now)();
        let Some(releases) = releases else {
            self.look.next = Some(now + AFTER_A_FAILURE);
            self.look.check = Check::Failed;
            return;
        };
        self.look.next = Some(now + BETWEEN);
        self.look.check = Check::Done(now);

        let workspace = self.store.workspace();
        let is = |kept: Option<&str>, version: &Version| kept == Some(&*version.to_string());
        let newest = newest(&updates.running, releases);
        let newest = newest.filter(|(v, _)| !is(workspace.skipped_version(), v));
        let Some((version, files)) = newest else {
            self.look.newer = None;
            self.look.ready = None;
            return;
        };
        let hopeless = self.look.refused || is(workspace.failed_version(), &version);
        let known = self.look.newer.as_ref().filter(|n| n.version == version);
        if known.is_some_and(|n| match n.stage {
            Stage::Ready => true,
            Stage::Failed(_) => hopeless,
            _ => false,
        }) {
            return;
        }
        let has_all = updates.install.as_ref().is_some_and(|install| {
            let package = install.package(&version.to_string());
            let mut needed = [LIST, SIGNATURE, &package].into_iter();
            needed.all(|name| files.iter().any(|f| f == name))
        });
        let offered = has_all && !hopeless;
        self.look.ready = None;
        self.look.newer = Some(Newer {
            version: version.clone(),
            stage: if offered { Stage::Offered } else { Stage::Out },
        });
        if !offered {
            self.tell_once(&version, Event::NewVersion(version.clone()));
        } else if self.store.workspace().looks_for_versions() {
            self.download_update();
        }
    }

    fn tell_once(&mut self, version: &Version, event: Event) {
        let version = version.to_string();
        if self.store.workspace().told_version() == Some(&version) {
            return;
        }
        // Not kept: it is said again after the next start, which is better than an error now.
        let _ = self.store.change(|w| {
            w.set_told_version(version);
            Ok(())
        });
        self.send(event);
    }

    pub(crate) fn download_update(&mut self) {
        let updates = self.config.updates.clone();
        let Some((updates, install)) = updates.and_then(|u| Some((u.clone(), u.install?))) else {
            return;
        };
        let files = install::files(&self.updates_folder());
        let newer = self.look.newer.as_mut();
        let Some(newer) = newer.filter(|n| n.stage == Stage::Offered) else {
            return;
        };
        newer.stage = Stage::Downloading;
        let version = newer.version.clone();
        let work = fetch(updates, install, version.to_string(), files);
        let task = self.spawn(async move { Answer::Update(version, work.await) });
        self.look.downloading = Some(task);
    }

    pub(crate) fn update_came(&mut self, version: &Version, result: Result<Ready, Failure>) {
        let newer = self.look.newer.as_mut();
        // The download may not be wanted any more.
        let wanted = newer.filter(|n| n.version == *version && n.stage == Stage::Downloading);
        let Some(newer) = wanted else {
            return;
        };
        self.look.downloading = None;
        match result {
            Ok(ready) => {
                newer.stage = Stage::Ready;
                self.look.ready = Some(ready);
                self.tell_once(version, Event::UpdateReady(version.clone()));
            }
            // Not worth a message: the next look tries again.
            Err(failure) if !failure.lasting => {
                newer.stage = Stage::Failed(failure.why);
                self.look.next = Some((self.config.now)() + AFTER_A_FAILURE);
            }
            Err(failure) => self.update_failed(failure),
        }
    }

    /// Tells the person that the newer version is not put in place.
    fn update_failed(&mut self, failure: Failure) {
        self.forget_download();
        let Some(newer) = &mut self.look.newer else {
            return;
        };
        newer.stage = Stage::Failed(failure.why.clone());
        let version = newer.version.clone();
        let text = version.to_string();
        // Not kept: it is tried once more, and fails again.
        let _ = self.store.change(|w| {
            w.set_told_version(text.clone());
            if failure.lasting {
                w.set_failed_version(text);
            }
            Ok(())
        });
        let event = Event::UpdateFailed {
            version,
            why: failure.why,
        };
        if self.is_heard() {
            self.send(event);
        } else {
            self.look.said = Some(event);
        }
    }

    fn forget_download(&mut self) {
        self.look.downloading = None;
        self.look.ready = None;
        let _ = fs::remove_dir_all(install::files(&self.updates_folder()));
    }

    pub(crate) fn set_look_for_versions(&mut self, look: bool) {
        self.change(|w| {
            w.set_look_for_versions(look);
            Ok(())
        });
        self.look.next = None;
        if look {
            return self.look_for_a_version();
        }
        if self.look.asking.take().is_some() {
            self.look.check = Check::Never;
        }
        if self.look.downloading.take().is_some()
            && let Some(newer) = &mut self.look.newer
        {
            newer.stage = Stage::Offered;
        }
    }

    pub(crate) fn skip_version(&mut self) {
        let Some(newer) = self.look.newer.take() else {
            return;
        };
        self.forget_download();
        self.change(|w| {
            w.set_skipped_version(newer.version.to_string());
            Ok(())
        });
    }

    pub(crate) fn restart_to_update(&mut self) {
        match self.hand_over(true) {
            None => {}
            Some(Ok(())) => self.send(Event::Restart),
            Some(Err(failure)) => self.update_failed(failure),
        }
    }

    /// The person quits, and every session has stopped.
    pub(crate) fn update_at_quit(&mut self) {
        if self.store.workspace().looks_for_versions()
            && let Some(Err(failure)) = self.hand_over(false)
            && failure.lasting
        {
            // Nobody hears it any more, but this version is not tried again.
            self.update_failed(failure);
        }
    }

    /// None: nothing is ready, or the helper has it already.
    fn hand_over(&mut self, restart: bool) -> Option<Result<(), Failure>> {
        let ready = self.look.ready.as_ref()?;
        let install = self.config.updates.as_ref()?.install.as_ref()?;
        if self.look.handed_over {
            return None;
        }
        let (folder, program) = (self.updates_folder(), &self.config.program);
        let done = install::hand_over(&folder, program, install, ready, restart);
        self.look.handed_over = done.is_ok();
        Some(done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_that_a_person_wants() {
        let releases = |tags: &[&str]| {
            let release = |tag: &&str| Release {
                tag: tag.to_string(),
                files: Vec::new(),
            };
            tags.iter().map(release).collect::<Vec<_>>()
        };
        let all = [
            "v0.1.0-alpha.10",
            "v0.1.0-alpha.9",
            "v0.1.0",
            "0.9.0",
            "v0.2.0-beta.1",
            "x",
        ];
        for (running, tags, expected) in [
            ("0.1.0-alpha.9", &all[..2], Some("0.1.0-alpha.10")),
            ("0.1.0-alpha.10", &all[..2], None),
            ("0.1.0-alpha.9", &all, Some("0.2.0-beta.1")),
            ("0.0.9", &all, Some("0.1.0")),
            ("0.1.0", &all, None),
            ("0.3.0", &all, None),
        ] {
            let found = newest(&running.parse().unwrap(), releases(tags));
            assert_eq!(
                found.map(|(v, _)| v.to_string()).as_deref(),
                expected,
                "{running}"
            );
        }
    }
}
