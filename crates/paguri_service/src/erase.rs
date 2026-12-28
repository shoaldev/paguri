//! Removes everything of Paguri from the computer, before the app itself goes (011, FR-005).

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use paguri_core::aws_files::{Paths, clean_up};
use paguri_core::workspace::Store;

use crate::keychain::Keychain;
use crate::{Error, iam, sso};

/// The entries of the AWS files and of the keychain, the logins on the pages of companies, and what
/// the window keeps. The first failure ends it, with the list of what is left still there, so that
/// it can be tried again. The caller has the `instance::Instance` of the folder; its file stays.
pub fn erase(folder: &Path, paths: &Paths, keychain: &dyn Keychain) -> Result<(), Error> {
    let mut store = Store::open(folder)?;
    if let Some(error) = clean_up(&mut store, paths)?.pop() {
        return Err(error.into());
    }
    let workspace = store.workspace();
    for integration in workspace.integrations() {
        keychain.delete(&sso::name(integration))?;
    }
    for session in workspace.sessions() {
        keychain.delete(&iam::name(session.id()))?;
    }
    drop(store);
    // The list of what is in the keychain goes last.
    let gone = |name: &str| {
        let path = folder.join(name);
        let removed = if path.is_dir() {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
        match removed {
            Err(error) if error.kind() != ErrorKind::NotFound => {
                let kind = error.kind();
                Err(paguri_core::Error::NotWritable { path, kind })
            }
            _ => Ok(()),
        }
    };
    for name in ["update", "saml", "window.json", "workspace.json"] {
        gone(name)?;
    }
    Ok(())
}
