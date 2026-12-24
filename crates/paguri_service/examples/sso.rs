//! For developers: sign in, choose a role, and use it with the AWS CLI (003, quickstart.md).
//! Only with a personal test account. Cargo never puts an example into the program.

use std::error::Error;
use std::io::{Write, stdin, stdout};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::SystemTime;

use paguri_aws::{Client, Error as AwsError};
use paguri_core::aws_files::Paths;
use paguri_core::integration::{Integration, clean_start_url};
use paguri_core::profile::ProfileName;
use paguri_core::session::{SessionId, SessionKind, State};
use paguri_service::keychain::SystemKeychain;
use paguri_service::sso::Sso;
use paguri_service::{Command, Config, Event, Service, Snapshot};
use tokio::runtime::Runtime;
use tokio::sync::mpsc::UnboundedReceiver;

const USAGE: &str = "sso [sign-out] <start URL> <region> [profile, else paguri-dev]";

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let mut args: Vec<_> = std::env::args().skip(1).collect();
    let sign_out = args.first().is_some_and(|a| a == "sign-out");
    if sign_out {
        args.remove(0);
    }
    let (start_url, region, profile) = match args.as_slice() {
        [url, region] => (clean_start_url(url)?, region, "paguri-dev"),
        [url, region, profile] if !sign_out => (clean_start_url(url)?, region, profile.as_str()),
        _ => return Err(USAGE.into()),
    };
    let profile = ProfileName::new(profile)?;

    let runtime = Runtime::new()?;
    let sso = Sso::new(SystemKeychain::new("dev.coris.paguri.dev"), Client::new);
    let home = std::env::home_dir().ok_or("There is no home folder")?;
    let variable = |name| std::env::var_os(name);
    let service = Service::start(Config {
        folder: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/paguri-dev"),
        paths: Paths::new(
            variable("AWS_SHARED_CREDENTIALS_FILE").as_deref(),
            variable("AWS_CONFIG_FILE").as_deref(),
            &home,
        ),
        source: sso.source(),
        now: Arc::new(SystemTime::now),
    })?;
    let mut app = App {
        events: service.commands().listen(),
        service,
        sso,
        runtime,
    };
    let result = app.run(sign_out, &start_url, region, profile);
    // Also after a failure: it takes the keys out of the credentials file.
    app.service.shut_down();
    result
}

struct App {
    service: Service,
    events: UnboundedReceiver<Event>,
    sso: Sso,
    runtime: Runtime,
}

impl App {
    fn run(
        &mut self,
        sign_out: bool,
        start_url: &str,
        region: &str,
        profile: ProfileName,
    ) -> Result<()> {
        let (integration, snapshot) = self.integration(start_url, region)?;
        if sign_out {
            self.runtime.block_on(self.sso.sign_out(&integration))?;
            println!("Signed out.");
            return Ok(());
        }
        let session = self.choose(&integration, &snapshot, profile)?;
        self.start(session)?;
        ask("Press Enter to stop: ")?;
        Ok(())
    }

    /// The one of an earlier run, or a new one; and the state.
    fn integration(&mut self, start_url: &str, region: &str) -> Result<(Integration, Snapshot)> {
        let find = |snapshot: Snapshot| {
            let mut all = snapshot.integrations.iter();
            let found = all.find(|i| i.start_url == start_url && i.region == region);
            Some((found.cloned()?, snapshot))
        };
        if let Some(found) = find(self.changed()?) {
            return Ok(found);
        }
        let added = self.send(Command::AddIntegration {
            alias: start_url.into(),
            start_url: start_url.into(),
            region: region.into(),
        })?;
        find(added).ok_or_else(|| "The integration was not added".into())
    }

    fn choose(
        &mut self,
        integration: &Integration,
        snapshot: &Snapshot,
        profile: ProfileName,
    ) -> Result<SessionId> {
        let roles = match self.runtime.block_on(self.sso.roles(integration)) {
            Err(paguri_service::Error::Aws(AwsError::NotSignedIn)) => {
                self.sign_in(integration)?;
                self.runtime.block_on(self.sso.roles(integration))?
            }
            roles => roles?,
        };
        if roles.is_empty() {
            return Err("No account is assigned to you yet. Ask your AWS administrator".into());
        }
        for (index, role) in roles.iter().enumerate() {
            let number = index + 1;
            println!(
                "{number:4}  {}  {}  {}",
                role.account_id, role.account_name, role.role
            );
        }
        let number: usize = ask("Which role? ")?.parse()?;
        let role = number.checked_sub(1).and_then(|i| roles.get(i));
        let role = role.ok_or("There is no role with this number")?;

        let kind = SessionKind::SingleSignOn {
            integration: integration.id(),
            account_id: role.account_id.clone(),
            role: role.role.clone(),
        };
        let mut all = snapshot.sessions.iter();
        if let Some((session, _)) = all.find(|(s, _)| s.kind == kind && s.profile == profile) {
            return Ok(session.id());
        }
        if !snapshot.profiles.contains(&profile) {
            self.send(Command::AddProfile(profile.clone()))?;
        }
        let snapshot = self.send(Command::AddSession {
            alias: role.account_name.clone(),
            kind,
            profile,
            region: integration.region.clone(),
        })?;
        let (session, _) = snapshot.sessions.last().ok_or("There is no session")?;
        Ok(session.id())
    }

    /// The state after the command, or why it failed.
    fn send(&mut self, command: Command) -> Result<Snapshot> {
        let commands = self.service.commands();
        commands.send(command);
        // A new listener gets the state once the command is done.
        let mut before = std::mem::replace(&mut self.events, commands.listen());
        let snapshot = self.changed()?;
        while let Ok(event) = before.try_recv() {
            if let Event::Failed { error, .. } = event {
                return Err(error.into());
            }
        }
        Ok(snapshot)
    }

    fn sign_in(&self, integration: &Integration) -> Result<()> {
        let extendable = self
            .runtime
            .block_on(self.sso.sign_in(integration, |code| {
                println!("The page has to show this code: {}", code.code);
                println!("{}", code.url);
                if open::that_detached(&code.url).is_err() {
                    println!("The browser did not open. Open the address above.");
                }
            }))?;
        let answer = if extendable { "yes" } else { "no" };
        println!("Signed in. It can be extended: {answer}");
        Ok(())
    }

    fn start(&mut self, session: SessionId) -> Result<()> {
        let start = |agreement| Command::Start { session, agreement };
        self.service.commands().send(start(None));
        loop {
            match self.event()? {
                Event::AskToReplace {
                    profile, question, ..
                } => {
                    println!("There is an entry for the profile {profile} already:");
                    for file in &question.files {
                        println!("  {}, copy: {}", file.path.display(), file.copy.display());
                    }
                    if ask("Replace it? (yes) ")? != "yes" {
                        return Err("Nothing was changed".into());
                    }
                    let agreement = Some(question.agreement);
                    self.service.commands().send(start(agreement));
                }
                Event::Changed(snapshot) => {
                    let mut all = snapshot.sessions.iter();
                    let active =
                        all.find(|(s, state)| s.id() == session && *state == State::Active);
                    if let Some((session, _)) = active {
                        let profile = &session.profile;
                        println!("Try: aws sts get-caller-identity --profile {profile}");
                        return Ok(());
                    }
                }
                _ => {}
            }
        }
    }

    fn changed(&mut self) -> Result<Snapshot> {
        loop {
            if let Event::Changed(snapshot) = self.event()? {
                return Ok(snapshot);
            }
        }
    }

    fn event(&mut self) -> Result<Event> {
        match self.events.blocking_recv() {
            Some(Event::Failed { error, .. }) => Err(error.into()),
            Some(event) => Ok(event),
            None => Err("The service has stopped".into()),
        }
    }
}

fn ask(question: &str) -> Result<String> {
    print!("{question}");
    stdout().flush()?;
    let mut answer = String::new();
    stdin().read_line(&mut answer)?;
    Ok(answer.trim().into())
}
