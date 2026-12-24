//! The program: where its data is, and the service that the window shows.

use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use paguri_aws::Client;
use paguri_core::aws_files::Paths;
use paguri_service::browser::SystemBrowser;
use paguri_service::iam::Iam;
use paguri_service::instance::{self, Claim};
use paguri_service::keychain::SystemKeychain;
use paguri_service::saml::Saml;
use paguri_service::sso::Sso;
use paguri_service::{Config, Service};

/// A development build must not meet the data of an installed one.
const DEVELOPMENT: bool = cfg!(debug_assertions);

fn main() {
    // Without a home folder: the current one. The window says what cannot be written.
    let home = env::home_dir().unwrap_or_default();
    let folder = folder(env::consts::OS, &home, |name| env::var_os(name));
    // Before anything else: the start of a service removes the entries of another copy.
    let instance = match instance::claim(&folder) {
        Ok(Claim::First(instance)) => Ok(instance),
        Ok(Claim::Shown) => return,
        Err(error) => Err(error),
    };
    let service = instance.as_ref().map_err(Clone::clone);
    let service = service.and_then(|instance| {
        let service = Service::start(config(&home, &folder))?;
        instance.listen(service.commands().clone());
        Ok(service)
    });
    paguri_ui::run(service, folder);
}

fn config(home: &Path, folder: &Path) -> Config {
    let keychain = if DEVELOPMENT {
        "dev.coris.paguri.dev"
    } else {
        "dev.coris.paguri"
    };
    let sso = Sso::new(SystemKeychain::new(keychain), Client::new);
    let saml = Saml::new(SystemBrowser::default(), Client::new, folder);
    let user = env::var(if cfg!(windows) { "USERNAME" } else { "USER" });
    let iam = Iam::new(
        SystemKeychain::new(keychain),
        Client::new,
        &user.unwrap_or_default(),
    );
    Config {
        folder: folder.into(),
        paths: Paths::new(
            env::var_os("AWS_SHARED_CREDENTIALS_FILE").as_deref(),
            env::var_os("AWS_CONFIG_FILE").as_deref(),
            home,
        ),
        source: iam.source(saml.source(sso.source())),
        sso,
        saml,
        iam,
        now: Arc::new(SystemTime::now),
    }
}

/// Where `workspace.json` and `window.json` are (004, research R13).
fn folder(os: &str, home: &Path, variable: impl Fn(&str) -> Option<OsString>) -> PathBuf {
    let (parent, name) = match os {
        "macos" => (home.join("Library/Application Support"), "Paguri"),
        "windows" => {
            let roaming = variable("APPDATA").map(PathBuf::from);
            (
                roaming.unwrap_or_else(|| home.join("AppData/Roaming")),
                "Paguri",
            )
        }
        _ => {
            let config = variable("XDG_CONFIG_HOME").map(PathBuf::from);
            // The specification of XDG says that a relative path does not count.
            let config = config.filter(|path| path.is_absolute());
            (config.unwrap_or_else(|| home.join(".config")), "paguri")
        }
    };
    match (DEVELOPMENT, name) {
        (false, name) => parent.join(name),
        (true, "Paguri") => parent.join("Paguri Dev"),
        (true, _) => parent.join("paguri-dev"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_system_has_its_folder() {
        // Tests are a development build.
        for (os, set, expected) in [
            (
                "macos",
                None,
                "/home/a/Library/Application Support/Paguri Dev",
            ),
            ("linux", None, "/home/a/.config/paguri-dev"),
            ("linux", Some(("XDG_CONFIG_HOME", "/x")), "/x/paguri-dev"),
            (
                "linux",
                Some(("XDG_CONFIG_HOME", "x")),
                "/home/a/.config/paguri-dev",
            ),
            ("windows", Some(("APPDATA", "/r")), "/r/Paguri Dev"),
            ("windows", None, "/home/a/AppData/Roaming/Paguri Dev"),
        ] {
            let variable = |name: &str| {
                let (key, value) = set?;
                (key == name).then(|| value.into())
            };
            let found = folder(os, Path::new("/home/a"), variable);
            // On Windows, `/x` is not absolute.
            if cfg!(unix) || set.is_none() {
                assert_eq!(found, Path::new(expected), "{os} {set:?}");
            }
        }
    }
}
