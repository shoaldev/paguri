//! Runs the sessions. It owns the state; the window and the tray send commands and read events.

mod integrations;
pub mod keychain;
mod sessions;
pub mod sso;

use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::SystemTime;

use paguri_core::aws_files::{Agreement, Paths, Question};
use paguri_core::integration::{Integration, IntegrationId};
use paguri_core::keys::Keys;
use paguri_core::profile::ProfileName;
use paguri_core::session::{Session, SessionId, SessionKind, State};
use paguri_core::workspace::{Store, Workspace};
use tokio::sync::mpsc;

pub use paguri_aws::Code;
pub use sessions::Runner;

use crate::sso::Sso;

pub type KeysFuture = Pin<Box<dyn Future<Output = Result<Keys, Error>> + Send>>;
/// Gets keys for a session: `sso::Sso::source`, or what a test answers.
pub type Source = Arc<dyn Fn(&Workspace, Session) -> KeysFuture + Send + Sync>;

pub struct Config {
    /// Where `workspace.json` is.
    pub folder: PathBuf,
    pub paths: Paths,
    pub source: Source,
    /// Logs in to the integrations and lists their roles.
    pub sso: Sso,
    /// The clock of the system; tests pass their own.
    pub now: Arc<dyn Fn() -> SystemTime + Send + Sync>,
}

#[derive(Debug, Clone)]
pub enum Command {
    /// Logs in, adds it as soon as AWS has given a code, and syncs.
    AddIntegration {
        alias: String,
        start_url: String,
        region: String,
    },
    RenameIntegration {
        integration: IntegrationId,
        alias: String,
    },
    /// Brings every account and role in as sessions; logs in first if needed.
    Sync(IntegrationId),
    /// Also when the person is still logged in; then syncs.
    LogIn(IntegrationId),
    /// The one that waits for the person, and those behind it.
    CancelLogIn,
    /// Removes the sessions and remembers what the person set for them.
    LogOut(IntegrationId),
    DeleteIntegration(IntegrationId),
    AddSession {
        alias: String,
        kind: SessionKind,
        profile: ProfileName,
        region: String,
    },
    ChangeSession(Session),
    /// Adds the profile if there is none with this name.
    UseProfile {
        session: SessionId,
        profile: ProfileName,
    },
    DeleteSession(SessionId),
    AddProfile(ProfileName),
    RenameProfile {
        from: ProfileName,
        to: ProfileName,
    },
    DeleteProfile(ProfileName),
    /// For sessions that are added later.
    SetDefaultRegion(String),
    Start {
        session: SessionId,
        /// From the question that was answered with yes.
        agreement: Option<Agreement>,
    },
    Stop(SessionId),
    /// Sends `Event::Changed` at once, then every event.
    Listen(mpsc::UnboundedSender<Event>),
    ShutDown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Changed(Snapshot),
    AskToReplace {
        session: SessionId,
        profile: ProfileName,
        question: Question,
    },
    StoppedByAnother {
        stopped: SessionId,
        by: SessionId,
        profile: ProfileName,
    },
    /// The login cannot be extended, and sessions of it are active.
    LoginEnds {
        integration: IntegrationId,
        ends_at: SystemTime,
        active: usize,
    },
    /// Never without a session that stopped.
    LoginEnded {
        integration: IntegrationId,
        stopped: Vec<SessionId>,
    },
    /// After a sync: AWS has none for this person.
    NoRoles(IntegrationId),
    Failed {
        about: About,
        error: Error,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum About {
    Nothing,
    Session(SessionId),
    Integration(IntegrationId, Step),
    /// It was not added.
    NewIntegration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    LogIn,
    Sync,
    LogOut,
}

/// Not saved: the keychain knows who is logged in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    LoggedOut,
    LoggedIn,
    /// Logs in, or waits for its turn to; syncs; logs out.
    Busy,
}

/// The login that waits for the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    /// None: the one that is being added.
    pub integration: Option<IntegrationId>,
    /// None until AWS has given it. The caller opens its address.
    pub code: Option<Code>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub integrations: Vec<(Integration, Link)>,
    pub login: Option<Waiting>,
    pub sessions: Vec<(Session, State)>,
    pub profiles: Vec<ProfileName>,
    pub default_region: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Aws(#[from] paguri_aws::Error),
    #[error(
        "The keychain of this computer is missing or locked. Paguri keeps sign-ins nowhere else"
    )]
    KeychainUnavailable,
    #[error("The keys ended and there were no new ones")]
    KeysEnded,
    #[error("Another program changed the keys of the profile {0}")]
    EntryChanged(ProfileName),
    #[error(transparent)]
    Core(#[from] paguri_core::Error),
}

/// Every failure is one of these (003, FR-009); the error itself has the sentence for the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    NotSignedIn,
    AccessDenied,
    NoNetwork,
    SlowedDown,
    WrongInput,
    KeychainUnavailable,
    AwsFileNotWritable,
    Unexpected,
}

impl Error {
    pub fn kind(&self) -> Kind {
        use paguri_aws::Error as Aws;
        use paguri_core::Error as Core;
        match self {
            Self::Aws(Aws::NotSignedIn | Aws::TimedOut) => Kind::NotSignedIn,
            Self::Aws(Aws::AccessDenied) => Kind::AccessDenied,
            Self::Aws(Aws::NoNetwork) => Kind::NoNetwork,
            Self::Aws(Aws::SlowedDown) => Kind::SlowedDown,
            Self::Aws(Aws::WrongInput(_)) | Self::Core(Core::WrongInput(_)) => Kind::WrongInput,
            Self::KeychainUnavailable => Kind::KeychainUnavailable,
            Self::EntryChanged(_)
            | Self::Core(
                Core::NotReadable { .. }
                | Core::NotWritable { .. }
                | Core::InUse { .. }
                | Core::NotUnderstood { .. },
            ) => Kind::AwsFileNotWritable,
            Self::Aws(Aws::Unexpected(_))
            | Self::KeysEnded
            | Self::Core(Core::NewerWorkspace { .. }) => Kind::Unexpected,
        }
    }

    /// Whether asking for keys again later makes sense.
    fn may_pass(&self) -> bool {
        matches!(
            self.kind(),
            Kind::NoNetwork | Kind::SlowedDown | Kind::KeychainUnavailable
        )
    }
}

/// Sends commands; clones reach the same service. After it has shut down they do nothing.
#[derive(Clone)]
pub struct Commands(mpsc::UnboundedSender<Command>);

impl Commands {
    pub fn send(&self, command: Command) {
        let _ = self.0.send(command);
    }

    pub fn listen(&self) -> mpsc::UnboundedReceiver<Event> {
        let (sender, events) = mpsc::unbounded_channel();
        self.send(Command::Listen(sender));
        events
    }
}

/// The service on a thread of its own.
pub struct Service {
    commands: Commands,
    thread: JoinHandle<()>,
}

impl Service {
    pub fn start(config: Config) -> Result<Self, Error> {
        let (commands, runner) = prepare(config)?;
        // The runner stays on this thread, where it may wait for a file; keys are asked for on the
        // other one.
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build();
        let runtime = runtime.map_err(|e| paguri_core::Error::NotReadable {
            path: "tokio".into(),
            kind: e.kind(),
        })?;
        let thread = std::thread::spawn(move || runtime.block_on(runner.run()));
        Ok(Self { commands, thread })
    }

    pub fn commands(&self) -> &Commands {
        &self.commands
    }

    /// Stops every session and waits for the end.
    pub fn shut_down(self) {
        self.commands.send(Command::ShutDown);
        let _ = self.thread.join();
    }
}

/// Opens the workspace and removes what a killed Paguri left. Nothing runs before `Runner::run`.
pub fn prepare(config: Config) -> Result<(Commands, Runner), Error> {
    let mut store = Store::open(&config.folder)?;
    let left = paguri_core::aws_files::clean_up(&mut store, &config.paths)?;
    let (sender, receiver) = mpsc::unbounded_channel();
    let runner = Runner::new(config, store, receiver, left);
    Ok((Commands(sender), runner))
}
