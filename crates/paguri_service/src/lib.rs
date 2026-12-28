//! Runs the sessions. It owns the state; the window and the tray send commands and read events.

mod addresses;
pub mod browser;
mod codes;
mod console;
mod erase;
mod forms;
pub mod iam;
pub mod instance;
mod integrations;
pub mod keychain;
mod outage;
pub mod saml;
mod sessions;
pub mod sso;
mod tunnel;
mod updates;

use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::SystemTime;

use paguri_core::address::{Address, AddressId};
use paguri_core::aws_files::{Agreement, Paths, Question};
use paguri_core::integration::{Integration, IntegrationId};
use paguri_core::keys::{AccessKeys, Keys};
use paguri_core::list::{Filter, Segment};
use paguri_core::profile::ProfileName;
use paguri_core::session::{Draft, LoginRole, Session, SessionId, SessionKind, State};
use paguri_core::workspace::{Method, Store, Workspace};
use secrecy::SecretString;
use semver::Version;
use tokio::sync::mpsc;

pub use console::{ConsoleAddress, Purpose};
pub use erase::erase;
pub use paguri_aws::{Code, Error as AwsError};
pub use sessions::Runner;
pub use updates::{Check, HELPER, Install, Newer, Stage, Updates, Versions, help, release_page};

use crate::iam::Iam;
use crate::saml::Saml;
use crate::sso::Sso;

pub type KeysFuture = Pin<Box<dyn Future<Output = Result<Keys, Error>> + Send>>;
/// Gets keys for a session: `sso::Sso::source` in `saml::Saml::source` in `iam::Iam::source`, or what
/// a test answers.
pub type Source = Arc<dyn Fn(&Workspace, Session) -> KeysFuture + Send + Sync>;

pub struct Config {
    /// Where `workspace.json` is.
    pub folder: PathBuf,
    pub paths: Paths,
    /// Of this app: AWS tools run it for the keys with `credential-process-method`.
    pub program: PathBuf,
    pub source: Source,
    /// Logs in to the integrations and lists their roles.
    pub sso: Sso,
    /// Logs in on the pages of companies.
    pub saml: Saml,
    /// Keeps the keys of IAM users.
    pub iam: Iam,
    /// None: never asks for a newer version.
    pub updates: Option<Updates>,
    /// The clock of the system; tests pass their own.
    pub now: Arc<dyn Fn() -> SystemTime + Send + Sync>,
}

/// Keys as AWS tools want them, or one sentence that says why there are none (009,
/// contracts/command.md).
pub type HandedOut = Result<SecretString, String>;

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
    /// The one that waits for the person, on a page of a company too, and those behind it.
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
    /// Adds its address and its profile if they are new. Answers with `Event::Saved`.
    CreateSession {
        draft: Draft,
        /// Of an IAM User, and only of one.
        keys: Option<AccessKeys>,
    },
    /// Answers with `Event::Saved`.
    EditSession {
        session: SessionId,
        draft: Draft,
        /// None: those that are kept.
        keys: Option<AccessKeys>,
    },
    /// Gets keys for the draft and drops them. Answers with `Event::Tested`.
    TestSession {
        session: SessionId,
        draft: Draft,
        keys: Option<AccessKeys>,
    },
    CancelTest,
    /// Six digits, for the IAM User that `Snapshot::code` names.
    ConfirmCode {
        session: SessionId,
        code: SecretString,
    },
    /// The sessions that wait for this code are inactive.
    CancelCode,
    /// After `Event::CodeNeeded`: asks for the code of the IAM User.
    EnterCode(SessionId),
    /// One of those that the login includes; then starts the session.
    UseRole {
        session: SessionId,
        role: LoginRole,
    },
    AddAddress(String),
    /// Its login goes.
    EditAddress {
        address: AddressId,
        url: String,
    },
    /// Refused while sessions use it.
    DeleteAddress(AddressId),
    /// Deletes the browser profile.
    LogOutOfAddress(AddressId),
    /// After `Event::LoginNeeded`: opens the window, and starts what stopped for want of a login.
    LogInToAddress(AddressId),
    /// The person has logged in: closes the window and goes on.
    ContinueLogIn,
    ShowLogInWindow,
    ChangeSession(Session),
    /// Adds the profile if there is none with this name.
    UseProfile {
        session: SessionId,
        profile: ProfileName,
    },
    /// With the chained sessions that start from it.
    DeleteSession(SessionId),
    AddProfile(ProfileName),
    RenameProfile {
        from: ProfileName,
        to: ProfileName,
    },
    DeleteProfile(ProfileName),
    /// For sessions that are added later.
    SetDefaultRegion(String),
    /// Whether to ask GitHub once a day, and to install what is newer. Turned on, it asks at once.
    LookForVersions(bool),
    /// Asks GitHub now.
    CheckForVersions,
    /// The newer version, while it is `Stage::Offered`.
    DownloadUpdate,
    /// Answers with `Event::Restart` or `Event::UpdateFailed`.
    RestartToUpdate,
    /// Nothing more about this version.
    SkipVersion,
    /// Every session that runs or starts stops first.
    SetMethod(Method),
    /// Gets an address of the web console; the session stays as it is. Answers with
    /// `Event::Console`.
    Console {
        session: SessionId,
        purpose: Purpose,
    },
    SetConsoleHours(u8),
    /// In place of the one with this name.
    SaveSegment {
        name: String,
        filter: Filter,
    },
    DeleteSegment(String),
    /// From `paguri session generate`, with the number of a session. The answer can take as long as a
    /// renewal; none comes when the service ends.
    HandOut {
        session: u64,
        answer: mpsc::UnboundedSender<HandedOut>,
    },
    Start {
        session: SessionId,
        /// From the question that was answered with yes.
        agreement: Option<Agreement>,
    },
    Stop(SessionId),
    /// The computer woke up: asks at once for the keys that are due, whatever failed before.
    Woke,
    /// From a second copy of Paguri: sends `Event::Show`.
    Show,
    /// Sends `Event::Changed` at once, then every event.
    Listen(mpsc::UnboundedSender<Event>),
    /// The person ends the app: as `ShutDown`, and then a version that is ready is put in place.
    Quit,
    ShutDown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Changed(Snapshot),
    /// The person started Paguri again: the window is wanted.
    Show,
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
    /// AWS could not be reached for a minute, and sessions are active. Once until `NetworkBack`.
    NoNetwork {
        /// Of the first keys.
        ends_at: SystemTime,
    },
    /// After `NoNetwork`: AWS answered, or no session is active any more.
    NetworkBack,
    /// Never without a session that stopped.
    LoginEnded {
        integration: IntegrationId,
        stopped: Vec<SessionId>,
    },
    /// The company wants the person, and these sessions are active. Once until the next login.
    LoginNeeded {
        address: AddressId,
        /// Of the first keys.
        ends_at: SystemTime,
        sessions: Vec<SessionId>,
    },
    /// The keys of the IAM User end, and only a code gives new ones. Once until the next code.
    CodeNeeded {
        session: SessionId,
        /// Of the first keys.
        ends_at: SystemTime,
        /// The active ones.
        sessions: Vec<SessionId>,
    },
    /// AWS took a code of this IAM User.
    CodeAccepted(SessionId),
    /// The workspace and the keychain have what was in the form.
    Saved(SessionId),
    Tested {
        session: SessionId,
        result: Result<Passed, Error>,
    },
    /// Works for 15 minutes for whoever has the address.
    Console {
        session: SessionId,
        purpose: Purpose,
        address: ConsoleAddress,
    },
    /// The login does not include the role of the session, but these.
    ChooseRole {
        session: SessionId,
        roles: Vec<LoginRole>,
    },
    /// Once for each version.
    NewVersion(Version),
    /// The same for one that a restart puts in place.
    UpdateReady(Version),
    /// `why`: one sentence.
    UpdateFailed {
        version: Version,
        why: String,
    },
    /// The app has to end now; then the new version starts.
    Restart,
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
    /// It did not open; the session is as it was.
    Console(SessionId),
    Integration(IntegrationId, Step),
    /// It was not added.
    NewIntegration,
    Address(AddressId),
    /// The session was not created or edited.
    SessionForm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Passed {
    Whole,
    /// The access keys work; the code of the MFA device was not asked for.
    WithoutCode,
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

/// The window with the page of a company.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoginWindow {
    pub address: AddressId,
    /// The person is done, and Paguri gets the login.
    pub getting: bool,
}

/// The MFA code that sessions wait for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AskedCode {
    /// The IAM User.
    pub session: SessionId,
    /// How many codes were refused.
    pub refused: u32,
    pub checking: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub addresses: Vec<(Address, Link)>,
    /// Never beside `login`.
    pub window: Option<LoginWindow>,
    pub integrations: Vec<(Integration, Link)>,
    pub login: Option<Waiting>,
    pub code: Option<AskedCode>,
    pub sessions: Vec<(Session, State)>,
    /// Those that stopped for want of a login or a code, until they are active again or the person
    /// logs out.
    pub stopped: Vec<SessionId>,
    /// Only the person can bring back what stopped, or keep what is active: a login or a code is
    /// needed now. Not said of a login that will end.
    pub needs_login: bool,
    pub profiles: Vec<ProfileName>,
    pub default_region: String,
    pub method: Method,
    pub console_hours: u8,
    pub segments: Vec<Segment>,
    pub looks_for_versions: bool,
    pub versions: Box<Versions>,
    /// Those whose web console is on its way.
    pub opening: Vec<SessionId>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Aws(#[from] paguri_aws::Error),
    #[error(
        "The keychain of this computer is missing or locked. Paguri keeps sign-ins nowhere else"
    )]
    KeychainUnavailable,
    #[error("Install Chrome, Edge, Brave or Chromium")]
    NoBrowser,
    #[error(
        "Start the session again and choose Continue when you see the page of AWS. If the page \
         refused the browser, ask your administrator"
    )]
    LoginNotFinished,
    #[error("Close the browser window of the last login, then start again")]
    LoginWindowOpen,
    #[error("Your login includes no role in AWS. Ask your administrator")]
    NoRole,
    #[error("Your login does not include the role of this session")]
    OtherRoles(Vec<LoginRole>),
    #[error("An MFA code is needed")]
    CodeNeeded,
    #[error("Paguri runs already and does not answer. End it, then start it again")]
    AlreadyRuns,
    #[error("Paguri was moved or removed. Quit it and open it again")]
    ProgramGone,
    #[error("Edit the session and fill in the access keys")]
    NoAccessKeys,
    #[error("The session it starts from is not allowed any more")]
    AssumerRefused,
    #[error("The login of the session it starts from does not include its role")]
    AssumerLacksRole,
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
            Self::Aws(Aws::NotSignedIn | Aws::TimedOut)
            | Self::LoginNotFinished
            | Self::CodeNeeded => Kind::NotSignedIn,
            Self::Aws(
                Aws::AccessDenied
                | Aws::LoginRefused
                | Aws::KeysRefused
                | Aws::RoleRefused
                | Aws::ConsoleRefused,
            )
            | Self::NoRole
            | Self::AssumerRefused
            | Self::AssumerLacksRole
            | Self::OtherRoles(_) => Kind::AccessDenied,
            Self::Aws(Aws::NoNetwork) => Kind::NoNetwork,
            Self::Aws(Aws::SlowedDown) => Kind::SlowedDown,
            Self::Aws(Aws::WrongInput(_) | Aws::LoginTooOld | Aws::RegionOff | Aws::WrongCode)
            | Self::NoAccessKeys
            | Self::Core(Core::WrongInput(_) | Core::AddressInUse { .. }) => Kind::WrongInput,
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
            | Self::NoBrowser
            | Self::LoginWindowOpen
            | Self::AlreadyRuns
            | Self::ProgramGone
            | Self::Core(Core::NewerWorkspace { .. } | Core::PathNotUsable) => Kind::Unexpected,
        }
    }

    /// Whether asking for keys again later makes sense.
    fn may_pass(&self) -> bool {
        matches!(
            self.kind(),
            Kind::NoNetwork | Kind::SlowedDown | Kind::KeychainUnavailable
        ) || matches!(
            self,
            // The browser is being updated, or the window will be closed.
            Self::LoginNotFinished | Self::NoBrowser | Self::LoginWindowOpen | Self::CodeNeeded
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
        let to_end = commands.0.downgrade();
        let thread = std::thread::spawn(move || {
            #[cfg(unix)]
            runtime.spawn(end_with_the_system(to_end));
            #[cfg(not(unix))]
            drop(to_end);
            runtime.block_on(runner.run());
            // A keychain that asks the person, or AWS, may not hold up the end.
            runtime.shutdown_background();
        });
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

/// Linux says nothing else when the person logs out or shuts down (008, research R7).
#[cfg(unix)]
async fn end_with_the_system(commands: mpsc::WeakUnboundedSender<Command>) {
    use tokio::signal::unix::{SignalKind, signal};
    let kinds = [
        SignalKind::terminate(),
        SignalKind::interrupt(),
        SignalKind::hangup(),
    ];
    let [Ok(mut terminate), Ok(mut interrupt), Ok(mut hangup)] = kinds.map(signal) else {
        return;
    };
    tokio::select! {
        _ = terminate.recv() => {}
        _ = interrupt.recv() => {}
        _ = hangup.recv() => {}
    }
    if let Some(commands) = commands.upgrade() {
        let _ = commands.send(Command::ShutDown);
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
