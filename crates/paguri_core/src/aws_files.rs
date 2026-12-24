//! The AWS credentials and config files on disk (002, contracts/aws-files.md).

pub mod document;

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use crate::file;
use crate::keys::Keys;
use crate::profile::ProfileName;
use crate::workspace::{OwnedEntry, Store};
use crate::{Error, Result};
use document::Document;

/// How often an edit is made again because another program wrote in between.
const TRIES: usize = 5;

/// Where the two files are, as the person knows them: links are not followed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    pub credentials: PathBuf,
    pub config: PathBuf,
}

impl Paths {
    /// From the values of `AWS_SHARED_CREDENTIALS_FILE` and `AWS_CONFIG_FILE`, and the home folder.
    pub fn new(credentials: Option<&OsStr>, config: Option<&OsStr>, home: &Path) -> Self {
        let path = |value: Option<&OsStr>, name: &str| match value.filter(|v| !v.is_empty()) {
            None => home.join(".aws").join(name),
            Some(value) => match Path::new(value).strip_prefix("~") {
                Ok(rest) => home.join(rest),
                Err(_) => value.into(),
            },
        };
        Self {
            credentials: path(credentials, "credentials"),
            config: path(config, "config"),
        }
    }
}

/// Something Paguri did not write is in the way. Nothing was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub files: Vec<ForeignFile>,
    /// Send it back to agree.
    pub agreement: Agreement,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForeignFile {
    pub path: PathBuf,
    /// Where the copy is going to be.
    pub copy: PathBuf,
    /// The config file, of which only the lines about the role and Single Sign-On go.
    pub config: bool,
}

/// Agrees to replace what was found, and nothing that came later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agreement {
    credentials: Option<String>,
    config: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Put {
    Written,
    Ask(Question),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Renewed {
    Written,
    /// Somebody replaced the key lines. Nothing was written.
    Changed,
}

/// A file as it was read.
struct Content {
    bytes: Option<Vec<u8>>,
    document: Document,
}

impl Content {
    fn read(path: &Path) -> Result<Self> {
        let bytes = file::read(path)?;
        let document = Document::parse(bytes.as_deref().unwrap_or_default()).map_err(|p| {
            Error::NotUnderstood {
                path: path.into(),
                line: p.line,
                problem: p.what,
            }
        })?;
        Ok(Self { bytes, document })
    }

    /// False if another program wrote since `read`.
    fn write(&self, path: &Path) -> Result<bool> {
        file::replace(path, self.bytes.as_deref(), &self.document.to_bytes())
    }
}

/// Whether starting a session with this profile needs an answer first.
pub fn check(
    store: &mut Store,
    paths: &Paths,
    profile: &ProfileName,
    agreement: Option<&Agreement>,
) -> Result<Option<Question>> {
    let _lock = store.lock()?;
    let credentials = Content::read(&paths.credentials)?;
    let config = Content::read(&paths.config)?;
    ask(store, paths, profile, agreement, &credentials, &config)
}

fn ask(
    store: &Store,
    paths: &Paths,
    profile: &ProfileName,
    agreement: Option<&Agreement>,
    credentials: &Content,
    config: &Content,
) -> Result<Option<Question>> {
    let target = file::resolve(&paths.credentials)?;
    let known = record(store, &target, profile).map_or(&[][..], |r| &r.lines);
    let found = Agreement {
        credentials: credentials.document.foreign(profile, known),
        config: config.document.overriding(profile),
    };
    let agreed = |found: &Option<String>, agreed: Option<&Option<String>>| {
        found.is_none() || Some(found) == agreed
    };
    if agreed(&found.credentials, agreement.map(|a| &a.credentials))
        && agreed(&found.config, agreement.map(|a| &a.config))
    {
        return Ok(None);
    }
    let foreign = |path: &Path, config| ForeignFile {
        path: path.into(),
        config,
        copy: copies(path)
            .find(|copy| fs::symlink_metadata(copy).is_err())
            .unwrap_or_default(),
    };
    let mut files = Vec::new();
    if found.credentials.is_some() {
        files.push(foreign(&paths.credentials, false));
    }
    if found.config.is_some() {
        files.push(foreign(&paths.config, true));
    }
    Ok(Some(Question {
        files,
        agreement: found,
    }))
}

/// Writes the entry of a profile. An entry of ours is replaced, whichever session it was for; for
/// anything else the agreement is needed.
pub fn put(
    store: &mut Store,
    paths: &Paths,
    profile: &ProfileName,
    keys: &Keys,
    region: &str,
    agreement: Option<&Agreement>,
) -> Result<Put> {
    let _lock = store.lock()?;
    for _ in 0..TRIES {
        let mut credentials = Content::read(&paths.credentials)?;
        let mut config = Content::read(&paths.config)?;
        if let Some(question) = ask(store, paths, profile, agreement, &credentials, &config)? {
            return Ok(Put::Ask(question));
        }
        let folder = file::resolve(&paths.credentials)?;
        file::make_folder(file::parent(&folder))?;
        // Again: the folder may not have been there.
        let target = file::resolve(&paths.credentials)?;
        let old = record(store, &target, profile).cloned();

        // Both copies before the first change.
        let known = old.as_ref().map_or(&[][..], |r| &r.lines);
        let foreign = credentials.document.foreign(profile, known).is_some();
        if foreign && let Some(bytes) = &credentials.bytes {
            keep_copy(&paths.credentials, bytes)?;
        }
        let overriding = config.document.overriding(profile).is_some();
        if overriding && let Some(bytes) = &config.bytes {
            keep_copy(&paths.config, bytes)?;
            config.document.remove_overriding(profile);
            if !config.write(&file::resolve(&paths.config)?)? {
                continue;
            }
        }

        let written = credentials.document.put(profile, keys, region);
        let mut new = OwnedEntry {
            file: target.clone(),
            profile: profile.clone(),
            lines: written.lines,
            added_newline: written.added_newline
                || written.replaced && old.as_ref().is_some_and(|r| r.added_newline),
            // The last of our entries to go takes the file along.
            created_file: credentials.bytes.is_none()
                || store
                    .workspace()
                    .owned
                    .iter()
                    .any(|e| e.file == target && e.created_file),
        };
        if write_recorded(store, &credentials, old, &mut new)? {
            return Ok(Put::Written);
        }
    }
    Err(Error::InUse {
        path: paths.credentials.clone(),
    })
}

/// Changes the keys of an entry that `put` wrote.
pub fn renew(
    store: &mut Store,
    paths: &Paths,
    profile: &ProfileName,
    keys: &Keys,
) -> Result<Renewed> {
    let _lock = store.lock()?;
    for _ in 0..TRIES {
        let target = file::resolve(&paths.credentials)?;
        let Some(old) = record(store, &target, profile).cloned() else {
            return Ok(Renewed::Changed);
        };
        let mut credentials = Content::read(&target)?;
        let Some(lines) = credentials.document.renew(profile, keys, &old.lines) else {
            return Ok(Renewed::Changed);
        };
        let mut new = OwnedEntry {
            lines,
            ..old.clone()
        };
        if write_recorded(store, &credentials, Some(old), &mut new)? {
            return Ok(Renewed::Written);
        }
    }
    Err(Error::InUse {
        path: paths.credentials.clone(),
    })
}

/// Takes the entry of a profile out. Lines that somebody else wrote stay.
pub fn remove(store: &mut Store, profile: &ProfileName) -> Result<()> {
    let _lock = store.lock()?;
    let mut errors = take_out_all(store, |entry| entry.profile == *profile)?;
    errors.pop().map_or(Ok(()), Err)
}

/// What a killed Paguri left: temporary files with keys, and entries. What cannot be taken out now
/// is reported and stays recorded.
pub fn clean_up(store: &mut Store, paths: &Paths) -> Result<Vec<Error>> {
    let _lock = store.lock()?;
    let mut errors = Vec::new();

    let mut folders = BTreeSet::from([store.folder().to_path_buf()]);
    for path in [&paths.credentials, &paths.config] {
        match file::resolve(path) {
            Ok(target) => _ = folders.insert(file::parent(&target).into()),
            Err(error) => errors.push(error),
        }
        // A copy is written beside the link.
        folders.insert(file::parent(path).into());
    }
    let owned = store.workspace().owned.iter();
    folders.extend(owned.map(|e| file::parent(&e.file).to_path_buf()));
    for folder in folders {
        errors.extend(file::remove_leftovers(&folder).err());
    }

    errors.extend(take_out_all(store, |_| true)?);
    Ok(errors)
}

fn record<'a>(store: &'a Store, file: &Path, profile: &ProfileName) -> Option<&'a OwnedEntry> {
    let mut owned = store.workspace().owned.iter();
    owned.find(|e| e.file == file && e.profile == *profile)
}

/// Saves the record, then writes the file, so that a kill in between leaves nothing unknown. Until
/// the write is done the record knows the old and the new lines. False if another program wrote.
fn write_recorded(
    store: &mut Store,
    content: &Content,
    old: Option<OwnedEntry>,
    new: &mut OwnedEntry,
) -> Result<bool> {
    let with = |store: &Store, entry: Option<&OwnedEntry>| {
        let mut owned = store.workspace().owned.clone();
        owned.retain(|e| e.file != new.file || e.profile != new.profile);
        owned.extend(entry.cloned());
        owned
    };
    let mut both = new.clone();
    both.lines
        .extend(old.iter().flat_map(|r| r.lines.iter().cloned()));
    store.save_owned(with(store, Some(&both)))?;
    let written = content.write(&new.file);
    let now = match written {
        Ok(true) => Some(&*new),
        _ => old.as_ref(),
    };
    let saved = store.save_owned(with(store, now));
    let written = written?;
    saved?;
    Ok(written)
}

/// An entry that cannot be taken out stays recorded; why is given back.
fn take_out_all(store: &mut Store, wanted: impl Fn(&OwnedEntry) -> bool) -> Result<Vec<Error>> {
    let mut owned = store.workspace().owned.clone();
    let mut errors = Vec::new();
    let mut i = 0;
    while i < owned.len() {
        if !wanted(&owned[i]) {
            i += 1;
            continue;
        }
        match take_out(&owned[i]) {
            Ok(heir) => {
                let gone = owned.remove(i);
                let mut others = owned.iter_mut().filter(|e| e.file == gone.file);
                if let Some(heir) = others.find(|e| Some(e.profile.as_str()) == heir.as_deref()) {
                    heir.added_newline = true;
                }
            }
            Err(error) => {
                errors.push(error);
                i += 1;
            }
        }
    }
    if owned != store.workspace().owned {
        store.save_owned(owned)?;
    }
    Ok(errors)
}

/// Gives what `Document::remove` gives.
fn take_out(entry: &OwnedEntry) -> Result<Option<String>> {
    let path = &entry.file;
    for _ in 0..TRIES {
        let mut content = Content::read(path)?;
        let Some(before) = &content.bytes else {
            return Ok(None);
        };
        let heir = content
            .document
            .remove(&entry.profile, &entry.lines, entry.added_newline);
        let after = content.document.to_bytes();
        if after == *before {
            return Ok(None);
        }
        if after.is_empty() && entry.created_file {
            if file::read(path)?.as_ref() != Some(before) {
                continue;
            }
            let removed = fs::remove_file(path);
            return removed
                .map(|()| None)
                .map_err(|e| Error::not_writable(path, &e));
        }
        if content.write(path)? {
            return Ok(heir);
        }
    }
    Err(Error::InUse { path: path.clone() })
}

/// `credentials.before-paguri`, `credentials.2.before-paguri` and so on.
fn copies(path: &Path) -> impl Iterator<Item = PathBuf> {
    (1..).map(move |n: u32| {
        let mut name = path.as_os_str().to_owned();
        if n > 1 {
            name.push(format!(".{n}"));
        }
        name.push(".before-paguri");
        name.into()
    })
}

fn keep_copy(path: &Path, content: &[u8]) -> Result<()> {
    for copy in copies(path) {
        if file::create(&copy, content)? {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    struct Fixture {
        folder: tempfile::TempDir,
        paths: Paths,
        store: Store,
    }

    impl Fixture {
        fn new() -> Self {
            let folder = tempfile::tempdir().unwrap();
            let paths = Paths::new(None, None, folder.path());
            let store = Store::open(folder.path().join("paguri")).unwrap();
            Self {
                folder,
                paths,
                store,
            }
        }

        fn with(credentials: &str, config: &str) -> Self {
            let fixture = Self::new();
            fs::create_dir(fixture.aws()).unwrap();
            fs::write(&fixture.paths.credentials, credentials).unwrap();
            fs::write(&fixture.paths.config, config).unwrap();
            fixture
        }

        fn aws(&self) -> PathBuf {
            self.folder.path().join(".aws")
        }

        fn put(&mut self, n: u32, agreement: Option<&Agreement>) -> Result<Put> {
            let (store, paths) = (&mut self.store, &self.paths);
            put(store, paths, &p(), &keys(n), "eu-west-1", agreement)
        }

        fn ask(&mut self) -> Question {
            let question = check(&mut self.store, &self.paths, &p(), None).unwrap();
            question.expect("a question")
        }

        fn credentials(&self) -> String {
            fs::read_to_string(&self.paths.credentials).unwrap()
        }

        fn config(&self) -> String {
            fs::read_to_string(&self.paths.config).unwrap()
        }

        fn names(&self) -> Vec<String> {
            let mut names: Vec<_> = fs::read_dir(self.aws())
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }
    }

    fn p() -> ProfileName {
        ProfileName::new("p").unwrap()
    }

    fn keys(n: u32) -> Keys {
        let value = |name: &str| format!("{name}{n}").into();
        Keys::new(value("ASIA"), value("s"), value("t"), SystemTime::now()).unwrap()
    }

    #[test]
    fn finds_the_files() {
        let home = Path::new("/home/me");
        let paths = Paths::new(None, Some(OsStr::new("")), home);
        assert_eq!(paths.credentials, home.join(".aws").join("credentials"));
        assert_eq!(paths.config, home.join(".aws").join("config"));
        let paths = Paths::new(Some(OsStr::new("~/x/c")), Some(OsStr::new("/y")), home);
        assert_eq!(paths.credentials, home.join("x/c"));
        assert_eq!(paths.config, Path::new("/y"));
    }

    #[test]
    fn a_file_that_was_not_there_goes_again() {
        let mut f = Fixture::new();
        assert_eq!(f.put(1, None).unwrap(), Put::Written);
        assert!(
            f.credentials()
                .starts_with("[p]\naws_access_key_id = ASIA1\n")
        );
        assert_eq!(f.names(), ["credentials"]);
        remove(&mut f.store, &p()).unwrap();
        assert!(f.names().is_empty());
        assert!(f.store.workspace().owned.is_empty());
    }

    #[test]
    fn both_files_are_as_before() {
        let (credentials, config) = ("# mine\n[q]\na = b", "[profile p]\nregion = x\n");
        let mut f = Fixture::with(credentials, config);
        f.put(1, None).unwrap();
        renew(&mut f.store, &f.paths, &p(), &keys(2)).unwrap();
        assert!(f.credentials().contains("ASIA2"));
        assert!(!f.credentials().contains("ASIA1"));
        remove(&mut f.store, &p()).unwrap();
        assert_eq!(
            (f.credentials(), f.config()),
            (credentials.into(), config.into())
        );
        assert_eq!(f.names(), ["config", "credentials"]);
    }

    #[test]
    fn the_next_session_takes_the_entry_over() {
        let mut f = Fixture::with("[q]\na = b", "");
        f.put(1, None).unwrap();
        assert_eq!(f.put(2, None).unwrap(), Put::Written);
        assert_eq!(f.credentials().matches("[p]").count(), 1);
        assert!(f.credentials().contains("ASIA2"));
        assert_eq!(f.store.workspace().owned.len(), 1);
        remove(&mut f.store, &p()).unwrap();
        assert_eq!(f.credentials(), "[q]\na = b");
    }

    #[test]
    fn entries_come_out_in_any_order() {
        let q = ProfileName::new("q").unwrap();
        for original in [None, Some("[x]\na = b")] {
            for order in [[p(), q.clone()], [q.clone(), p()]] {
                let mut f = Fixture::with("", "");
                match original {
                    None => fs::remove_file(&f.paths.credentials).unwrap(),
                    Some(text) => fs::write(&f.paths.credentials, text).unwrap(),
                }
                f.put(1, None).unwrap();
                put(&mut f.store, &f.paths, &q, &keys(2), "x", None).unwrap();
                for profile in order {
                    remove(&mut f.store, &profile).unwrap();
                }
                let left = fs::read_to_string(&f.paths.credentials).ok();
                assert_eq!(left.as_deref(), original);
            }
        }
    }

    #[test]
    fn asks_before_it_touches_anything() {
        let (credentials, config) = ("[p]\nk = v\n", "[profile p]\nrole_arn = x\n");
        let mut f = Fixture::with(credentials, config);
        let question = f.ask();
        let paths: Vec<_> = question.files.iter().map(|f| f.path.clone()).collect();
        assert_eq!(paths, [f.paths.credentials.clone(), f.paths.config.clone()]);
        assert_eq!(f.put(1, None).unwrap(), Put::Ask(question));
        assert_eq!(
            (f.credentials(), f.config()),
            (credentials.into(), config.into())
        );
        assert_eq!(f.names(), ["config", "credentials"]);
    }

    #[test]
    fn keeps_copies_when_the_person_agrees() {
        let (credentials, config) = (
            "[p]\nk = v\n[q]\n",
            "[profile p]\nregion = x\nrole_arn = y\n",
        );
        let mut f = Fixture::with(credentials, config);
        let question = f.ask();
        let put = f.put(1, Some(&question.agreement)).unwrap();
        assert_eq!(put, Put::Written);
        let copies: Vec<_> = question
            .files
            .iter()
            .map(|f| fs::read_to_string(&f.copy).unwrap())
            .collect();
        assert_eq!(copies, [credentials, config]);
        assert!(!question.files[0].config && question.files[1].config);
        assert_eq!(f.config(), "[profile p]\nregion = x\n");
        remove(&mut f.store, &p()).unwrap();
        assert_eq!(f.credentials(), "[q]\n");
    }

    #[test]
    fn an_earlier_copy_stays() {
        let mut f = Fixture::with("[p]\nk = second\n", "");
        fs::write(f.aws().join("credentials.before-paguri"), "first").unwrap();
        let question = f.ask();
        f.put(1, Some(&question.agreement)).unwrap();
        let second = f.aws().join("credentials.2.before-paguri");
        assert_eq!(question.files[0].copy, second);
        assert_eq!(fs::read_to_string(second).unwrap(), "[p]\nk = second\n");
        let first = f.aws().join("credentials.before-paguri");
        assert_eq!(fs::read_to_string(first).unwrap(), "first");
    }

    #[test]
    fn asks_again_when_the_entry_changed_since() {
        let mut f = Fixture::with("[p]\nk = v\n", "");
        let agreement = f.ask().agreement;
        fs::write(&f.paths.credentials, "[p]\nk = w\n").unwrap();
        let put = f.put(1, Some(&agreement)).unwrap();
        assert!(matches!(put, Put::Ask(q) if q.agreement != agreement));
        assert_eq!(f.credentials(), "[p]\nk = w\n");
    }

    #[test]
    fn a_region_in_the_config_file_is_no_question() {
        let config = "[profile p]\nregion = x\noutput = json\n";
        let mut f = Fixture::with("", config);
        assert_eq!(f.put(1, None).unwrap(), Put::Written);
        assert_eq!(f.config(), config);
    }

    #[test]
    fn our_entry_is_foreign_once_somebody_changed_it() {
        let mut f = Fixture::with("", "");
        f.put(1, None).unwrap();
        let changed = f.credentials().replace("eu-west-1", "x");
        fs::write(&f.paths.credentials, changed).unwrap();
        assert_eq!(f.ask().files.len(), 1);
        remove(&mut f.store, &p()).unwrap();
        assert_eq!(f.credentials(), "[p]\nregion = x\n");
    }

    #[test]
    fn keys_of_somebody_else_are_not_renewed() {
        let mut f = Fixture::with("", "");
        f.put(1, None).unwrap();
        let changed = f.credentials().replace("ASIA1", "AKIA");
        fs::write(&f.paths.credentials, &changed).unwrap();
        let renewed = renew(&mut f.store, &f.paths, &p(), &keys(2)).unwrap();
        assert_eq!(renewed, Renewed::Changed);
        assert_eq!(f.credentials(), changed);
    }

    #[test]
    fn a_file_that_is_not_understood_is_not_written() {
        for (credentials, config) in [("hidden\n", ""), ("", "hidden\n")] {
            let mut f = Fixture::with(credentials, config);
            let error = f.put(1, None).unwrap_err();
            assert!(matches!(error, Error::NotUnderstood { line: 1, .. }));
            assert!(!format!("{error} {error:?}").contains("hidden"));
            assert_eq!(
                (f.credentials(), f.config()),
                (credentials.into(), config.into())
            );
        }
    }

    #[test]
    fn a_failed_write_leaves_the_record_as_it_was() {
        let mut f = Fixture::with("[q]\n", "");
        let mut permissions = fs::metadata(&f.paths.credentials).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&f.paths.credentials, permissions.clone()).unwrap();
        assert!(f.put(1, None).is_err());
        assert!(f.store.workspace().owned.is_empty());
        #[cfg(windows)]
        {
            #[allow(clippy::permissions_set_readonly_false)]
            permissions.set_readonly(false);
            fs::set_permissions(&f.paths.credentials, permissions).unwrap();
        }
    }

    #[test]
    fn the_next_start_cleans_up() {
        let mut f = Fixture::with("[q]\na = b", "");
        f.put(1, None).unwrap();
        fs::write(f.aws().join(".paguri-Ab12.tmp"), "ASIA").unwrap();
        // Killed: another start finds the same folder.
        f.store = Store::open(f.folder.path().join("paguri")).unwrap();
        assert_eq!(clean_up(&mut f.store, &f.paths).unwrap(), []);
        assert_eq!(f.credentials(), "[q]\na = b");
        assert_eq!(f.names(), ["config", "credentials"]);
        assert!(f.store.workspace().owned.is_empty());
    }

    #[test]
    fn a_record_without_an_entry_is_harmless() {
        // Killed after the record was saved and before the file was written.
        let mut f = Fixture::with("[q]\n", "");
        f.put(1, None).unwrap();
        fs::write(&f.paths.credentials, "[q]\n").unwrap();
        assert_eq!(clean_up(&mut f.store, &f.paths).unwrap(), []);
        assert_eq!(f.credentials(), "[q]\n");
        assert!(f.store.workspace().owned.is_empty());
    }

    #[test]
    fn what_cannot_be_cleaned_up_stays_recorded() {
        let mut f = Fixture::with("", "");
        f.put(1, None).unwrap();
        let whole = f.credentials();
        fs::write(&f.paths.credentials, format!("stray\n{whole}")).unwrap();
        assert_eq!(clean_up(&mut f.store, &f.paths).unwrap().len(), 1);
        assert_eq!(f.store.workspace().owned.len(), 1);
        fs::write(&f.paths.credentials, whole).unwrap();
        assert_eq!(clean_up(&mut f.store, &f.paths).unwrap(), []);
        assert_eq!(f.credentials(), "");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_stays_and_its_copy_is_beside_it() {
        use std::os::unix::fs::symlink;

        let mut f = Fixture::with("", "");
        let real = f.folder.path().join("dotfiles");
        fs::create_dir(&real).unwrap();
        fs::write(real.join("aws"), "[p]\nk = v\n").unwrap();
        fs::remove_file(&f.paths.credentials).unwrap();
        symlink("../dotfiles/aws", &f.paths.credentials).unwrap();

        let agreement = f.ask().agreement;
        f.put(1, Some(&agreement)).unwrap();
        assert!(fs::read_link(&f.paths.credentials).is_ok());
        let target = fs::read_to_string(real.join("aws")).unwrap();
        assert!(target.contains("ASIA1"));
        assert!(f.names().contains(&"credentials.before-paguri".into()));
        assert_eq!(fs::read_dir(&real).unwrap().count(), 1);
    }
}
