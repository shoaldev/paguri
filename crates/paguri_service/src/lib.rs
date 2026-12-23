//! Runs the sessions. It owns the state; the window and the tray send commands and read events.

mod sessions;

use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::SystemTime;

use paguri_core::aws_files::{Agreement, Paths, Question};
use paguri_core::keys::Keys;
use paguri_core::profile::ProfileName;
use paguri_core::session::{Session, SessionId, SessionKind, State};
use paguri_core::workspace::Store;
use tokio::sync::mpsc;

pub use sessions::Runner;

/// Why there are no keys. The sentence is shown to the person and must hold no secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceError {
    /// It may work later.
    Network(String),
    /// It will not.
    Refused(String),
}

pub type KeysFuture = Pin<Box<dyn Future<Output = Result<Keys, SourceError>> + Send>>;

pub struct Config {
    /// Where `workspace.json` is.
    pub folder: PathBuf,
    pub paths: Paths,
    /// Gets keys for a session.
    pub source: Arc<dyn Fn(Session) -> KeysFuture + Send + Sync>,
    /// The clock of the system; tests pass their own.
    pub now: Arc<dyn Fn() -> SystemTime + Send + Sync>,
}

#[derive(Debug, Clone)]
pub enum Command {
    AddSession {
        alias: String,
        kind: SessionKind,
        profile: ProfileName,
        region: String,
    },
    ChangeSession(Session),
    DeleteSession(SessionId),
    AddProfile(ProfileName),
    RenameProfile {
        from: ProfileName,
        to: ProfileName,
    },
    DeleteProfile(ProfileName),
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
    Failed {
        session: Option<SessionId>,
        error: Error,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub sessions: Vec<(Session, State)>,
    pub profiles: Vec<ProfileName>,
    pub default_region: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Network(String),
    #[error("{0}")]
    Refused(String),
    #[error("The keys ended and there were no new ones")]
    KeysEnded,
    #[error("Another program changed the keys of the profile {0}")]
    EntryChanged(ProfileName),
    #[error(transparent)]
    Core(#[from] paguri_core::Error),
}

impl From<SourceError> for Error {
    fn from(error: SourceError) -> Self {
        match error {
            SourceError::Network(text) => Self::Network(text),
            SourceError::Refused(text) => Self::Refused(text),
        }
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
