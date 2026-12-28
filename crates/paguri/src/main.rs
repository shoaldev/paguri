//! The program: where its data is, the service that the window shows, and the command that AWS tools
//! run for keys.

// A console would open beside the window. What tools read goes through pipes, which work without.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::env;
use std::ffi::OsString;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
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
use paguri_service::{Config, HELPER, Service, Updates, erase, help};
use secrecy::ExposeSecret as _;

/// A development build must not meet the data of an installed one.
const DEVELOPMENT: bool = cfg!(debug_assertions);
const KEYCHAIN: &str = if DEVELOPMENT {
    "dev.coris.paguri.dev"
} else {
    "dev.shoal.Paguri"
};
const VERSION: &str = env!("CARGO_PKG_VERSION");
const ERASE: &str = "This stops every session and removes the logins, access keys, sessions and settings of Paguri \
                     from this computer. Copies of your AWS files stay. If you want that, use: paguri erase --yes";

fn main() -> ExitCode {
    // Without a home folder: the current one. The window says what cannot be written.
    let home = env::home_dir().unwrap_or_default();
    let folder = folder(env::consts::OS, &home, |name| env::var_os(name));
    let mut arguments = env::args_os().skip(1);
    match arguments.next() {
        Some(a) if a == "session" => return session(arguments, &folder),
        Some(a) if a == "erase" => return finish(erased(arguments, &home, &folder)),
        Some(a) if a == "--version" => return finish(Ok(format!("paguri {VERSION}"))),
        // This is the copy that puts a new version in place (014, contracts/update.md).
        Some(a) if a == HELPER => {
            if let Some(pending) = arguments.next() {
                help(Path::new(&pending));
            }
            return ExitCode::SUCCESS;
        }
        // What a system adds when it opens an app.
        _ => {}
    }
    // Before anything else: the start of a service removes the entries of another copy.
    let instance = match instance::claim(&folder) {
        Ok(Claim::First(instance)) => Ok(instance),
        Ok(Claim::Shown) => return ExitCode::SUCCESS,
        Err(error) => Err(error),
    };
    let service = instance.as_ref().map_err(Clone::clone);
    let service = service.and_then(|instance| {
        let service = Service::start(config(&home, &folder))?;
        instance.listen(service.commands().clone());
        Ok(service)
    });
    paguri_ui::run(service, folder);
    ExitCode::SUCCESS
}

/// `paguri session generate <number>`: the keys on the standard output, or one sentence on the error
/// output (009, contracts/command.md). Never the app.
fn session(arguments: impl Iterator<Item = OsString>, folder: &Path) -> ExitCode {
    let arguments: Vec<_> = arguments.map(|a| a.into_string().ok()).collect();
    let number = match &arguments[..] {
        [Some(generate), Some(number)] if generate == "generate" => number.parse().ok(),
        _ => None,
    };
    let answer = match number {
        Some(number) => instance::keys(folder, number),
        None => Err("Use: paguri session generate <number>".into()),
    };
    finish(answer.map(|keys| keys.expose_secret().to_owned()))
}

/// A tool that does not read any more has no use for an error either.
fn finish(answer: Result<String, String>) -> ExitCode {
    let written = match &answer {
        Ok(line) => writeln!(std::io::stdout(), "{line}"),
        Err(sentence) => writeln!(std::io::stderr(), "{sentence}"),
    };
    if answer.is_ok() && written.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// `paguri erase --yes`, before the app is removed (011, contracts/command.md).
fn erased(
    arguments: impl Iterator<Item = OsString>,
    home: &Path,
    folder: &Path,
) -> Result<String, String> {
    if !arguments.eq(["--yes"]) {
        return Err(ERASE.into());
    }
    if folder.exists() {
        let sentence = |error: paguri_service::Error| format!("{error}.");
        let _alone = match instance::claim(folder).map_err(sentence)? {
            Claim::First(instance) => instance,
            Claim::Shown => return Err("Paguri runs. Quit it first, then try again.".into()),
        };
        let keychain = SystemKeychain::new(KEYCHAIN);
        erase(folder, &paths(home), &keychain).map_err(sentence)?;
    }
    // The lock is still in it.
    let _ = std::fs::remove_dir_all(folder);
    Ok("Everything of Paguri is removed. Now remove the app.".into())
}

fn paths(home: &Path) -> Paths {
    Paths::new(
        env::var_os("AWS_SHARED_CREDENTIALS_FILE").as_deref(),
        env::var_os("AWS_CONFIG_FILE").as_deref(),
        home,
    )
}

fn config(home: &Path, folder: &Path) -> Config {
    let sso = Sso::new(SystemKeychain::new(KEYCHAIN), Client::new);
    let saml = Saml::new(SystemBrowser::default(), Client::new, folder);
    let user = env::var(if cfg!(windows) { "USERNAME" } else { "USER" });
    let iam = Iam::new(
        SystemKeychain::new(KEYCHAIN),
        Client::new,
        &user.unwrap_or_default(),
    );
    // Now: on Linux it has another name once an update replaced it.
    let program = env::current_exe().unwrap_or_default();
    // Of a development build there are no releases. Any region will do.
    let updates = if DEVELOPMENT {
        None
    } else {
        Updates::new(VERSION, Client::new("us-east-1"), &program)
    };
    Config {
        folder: folder.into(),
        paths: paths(home),
        program,
        source: iam.source(saml.source(sso.source())),
        sso,
        saml,
        iam,
        updates,
        now: Arc::new(SystemTime::now),
    }
}

/// Where `workspace.json` and `window.json` are (004, research R13).
fn folder(os: &str, home: &Path, variable: impl Fn(&str) -> Option<OsString>) -> PathBuf {
    let (parent, name) = match os {
        "macos" => (home.join("Library/Application Support"), "Paguri"),
        "windows" => {
            // Not the one that goes along to other computers: a login of the browser is in it.
            let local = variable("LOCALAPPDATA").map(PathBuf::from);
            (
                local.unwrap_or_else(|| home.join("AppData/Local")),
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
            ("windows", Some(("LOCALAPPDATA", "/r")), "/r/Paguri Dev"),
            ("windows", None, "/home/a/AppData/Local/Paguri Dev"),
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
