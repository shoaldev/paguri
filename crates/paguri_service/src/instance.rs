//! One copy of Paguri for each data folder (008, research R8). A second one would remove the entries of
//! the first from the AWS files, so it only asks that one to show its window. `paguri session generate`
//! asks it for keys the same way (009, contracts/command.md).

use std::fs::{self, File, TryLockError};
use std::hash::{BuildHasher as _, RandomState};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use interprocess::local_socket::tokio::{Listener, Stream, prelude::*};
use interprocess::local_socket::{ListenerOptions, Name};
use secrecy::{ExposeSecret as _, SecretString};
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::runtime::Runtime;
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep, timeout};

use crate::{Command, Commands, Error, HandedOut};

/// The other copy may be about to end.
const PATIENCE: Duration = Duration::from_secs(10);
const TRY_AGAIN: Duration = Duration::from_millis(100);
/// For the few bytes of a question or an answer.
const TALK: Duration = Duration::from_secs(1);
const QUESTION: &[u8] = b"show\n";
const ANSWER: &str = "ok";
const LONGEST_QUESTION: u64 = 64;
/// A session token of AWS has some thousand bytes.
const LONGEST_ANSWER: u64 = 64 * 1024;
/// For a renewal, when the keys have ended.
const WAIT_FOR_KEYS: Duration = Duration::from_secs(20);
/// Of `paguri session generate`, with all that can hold up the app.
const LONGEST_WAIT: Duration = Duration::from_secs(25);
/// For an app that starts, or has too many questions at once.
const TRY_TO_REACH: Duration = Duration::from_secs(2);

const NOT_RUNNING: &str = "Paguri is not running. Open it and start the session, then try again.";
const NO_ANSWER: &str = "Paguri does not answer. Try again, or quit it and open it again.";
const ANOTHER: &str =
    "Another program answers in place of Paguri. Restart the computer, then try again.";

pub enum Claim {
    First(Instance),
    /// Another copy runs and shows its window now.
    Shown,
}

/// The right to be the only copy, until it is dropped or the process ends in any way.
pub struct Instance {
    _lock: File,
    folder: PathBuf,
}

/// Comes before `Service::start`, which cleans up the AWS files.
pub fn claim(folder: &Path) -> Result<Claim, Error> {
    let path = folder.join("instance.lock");
    let failed = |error: io::Error| paguri_core::Error::NotWritable {
        path: path.clone(),
        kind: error.kind(),
    };
    // Only the user may reach the socket in it.
    paguri_core::file::make_folder(folder)?;
    // Windows locks no file that is open only for appending.
    let mut options = File::options();
    let lock = options.create(true).read(true).append(true).open(&path);
    let lock = lock.map_err(failed)?;
    runtime().map_err(failed)?.block_on(async {
        let until = Instant::now() + PATIENCE;
        loop {
            match lock.try_lock() {
                Ok(()) => {
                    return Ok(Claim::First(Instance {
                        _lock: lock,
                        folder: folder.into(),
                    }));
                }
                Err(TryLockError::Error(error)) => return Err(failed(error).into()),
                Err(TryLockError::WouldBlock) => {}
            }
            if matches!(timeout(TALK, ask(folder)).await, Ok(Ok(true))) {
                return Ok(Claim::Shown);
            }
            if Instant::now() >= until {
                return Err(Error::AlreadyRuns);
            }
            sleep(TRY_AGAIN).await;
        }
    })
}

impl Instance {
    /// Hands each question of another copy to the service. Without a socket Paguri runs on, and the
    /// other copy says that it got no answer.
    pub fn listen(&self, commands: Commands) {
        let folder = self.folder.clone();
        std::thread::spawn(move || {
            let Ok(runtime) = runtime() else {
                return;
            };
            runtime.block_on(async {
                let Ok(listener) = listener(&folder) else {
                    return;
                };
                let Ok(allowed) = allowed(&folder) else {
                    return;
                };
                let proof = proof();
                if fs::write(proof_file(&folder), &proof).is_err() {
                    return;
                }
                loop {
                    match listener.accept().await {
                        Ok(other) => {
                            let commands = commands.clone();
                            if allowed(&other) {
                                tokio::spawn(answer(other, commands, proof.clone()));
                            }
                        }
                        // Too many open files, perhaps.
                        Err(_) => sleep(TALK).await,
                    }
                }
            });
        });
    }
}

fn runtime() -> io::Result<Runtime> {
    let mut runtime = tokio::runtime::Builder::new_current_thread();
    runtime.enable_all().build()
}

/// Whether the other copy shows its window.
async fn ask(folder: &Path) -> io::Result<bool> {
    let other = Stream::connect(name(folder)?).await?;
    (&other).write_all(QUESTION).await?;
    let answer = line(&other, LONGEST_ANSWER).await?.unwrap_or_default();
    Ok(proven(&answer, folder) == Some(ANSWER))
}

/// On Windows anyone can make a pipe with our name before Paguri runs. So each answer begins with a
/// number that only programs of this user can read. It goes only to one that may ask.
fn proof() -> String {
    // Made from random numbers of the system, and new for each start.
    let random = || RandomState::new().hash_one(0);
    format!("{:016x}{:016x}", random(), random())
}

fn proof_file(folder: &Path) -> PathBuf {
    folder.join("instance.proof")
}

/// What comes after the number, if it is the right one.
fn proven<'a>(answer: &'a str, folder: &Path) -> Option<&'a str> {
    // Now: a copy that has just started has a new one.
    let proof = fs::read_to_string(proof_file(folder)).ok()?;
    let (first, rest) = answer.split_once(' ')?;
    (!proof.is_empty() && first == proof).then_some(rest)
}

/// The keys of a session as AWS tools want them, or one sentence that says why there are none. It
/// starts nothing and writes nothing.
pub fn keys(folder: &Path, session: u64) -> HandedOut {
    let runtime = runtime().map_err(|_| NO_ANSWER)?;
    runtime.block_on(async {
        let answer = timeout(LONGEST_WAIT, ask_for_keys(folder, session));
        answer.await.unwrap_or_else(|_| Err(NO_ANSWER.into()))
    })
}

async fn ask_for_keys(folder: &Path, session: u64) -> HandedOut {
    let until = Instant::now() + TRY_TO_REACH;
    let app = loop {
        let name = name(folder).map_err(|_| NOT_RUNNING)?;
        match Stream::connect(name).await {
            Ok(app) => break app,
            Err(_) if !runs(folder) => return Err(NOT_RUNNING.into()),
            Err(_) if Instant::now() >= until => return Err(NO_ANSWER.into()),
            Err(_) => sleep(Duration::from_millis(20)).await,
        }
    };
    let question = format!("keys {session}\n");
    let answer = async {
        (&app).write_all(question.as_bytes()).await?;
        line(&app, LONGEST_ANSWER).await
    };
    let answer = answer.await.ok().flatten().ok_or(NO_ANSWER)?;
    match proven(&answer, folder).ok_or(ANOTHER)?.split_once(' ') {
        Some(("ok", keys)) => Ok(keys.into()),
        Some(("no", sentence)) => Err(sentence.into()),
        _ => Err(NO_ANSWER.into()),
    }
}

/// Whether some copy has the lock. Looks without making it.
fn runs(folder: &Path) -> bool {
    let lock = File::open(folder.join("instance.lock"));
    lock.is_ok_and(|lock| matches!(lock.try_lock_shared(), Err(TryLockError::WouldBlock)))
}

/// None for one that is too long or has no end.
async fn line(from: &Stream, longest: u64) -> io::Result<Option<String>> {
    let mut line = String::new();
    BufReader::new(from.take(longest))
        .read_line(&mut line)
        .await?;
    Ok(line.strip_suffix('\n').map(str::to_owned))
}

async fn answer(other: Stream, commands: Commands, proof: String) -> io::Result<()> {
    let question = timeout(TALK, line(&other, LONGEST_QUESTION)).await??;
    let question = question.unwrap_or_default();
    let answer: SecretString = if question.as_bytes() == QUESTION.trim_ascii_end() {
        // A service that has ended shows nothing.
        if commands.0.send(Command::Show).is_err() {
            return Ok(());
        }
        ANSWER.into()
    } else if let Some(Ok(session)) = question.strip_prefix("keys ").map(str::parse) {
        match hand_out(&commands, session).await {
            Some(Ok(keys)) => format!("ok {}", keys.expose_secret()).into(),
            Some(Err(sentence)) => format!("no {sentence}").into(),
            None => return Ok(()),
        }
    } else {
        return Ok(());
    };
    let write = async {
        (&other).write_all(format!("{proof} ").as_bytes()).await?;
        (&other)
            .write_all(answer.expose_secret().as_bytes())
            .await?;
        (&other).write_all(b"\n").await?;
        // Windows drops what was not read when the pipe closes.
        (&other).read(&mut [0]).await
    };
    timeout(TALK, write).await?.map(drop)
}

/// None if the service has ended, or knows nothing in time.
async fn hand_out(commands: &Commands, session: u64) -> Option<HandedOut> {
    let (answer, mut answers) = mpsc::unbounded_channel();
    commands.send(Command::HandOut { session, answer });
    timeout(WAIT_FOR_KEYS, answers.recv()).await.ok().flatten()
}

/// Whether the program on the other side may ask: only one of the user who runs this app, and not
/// `root` either. The socket has the mode for that, but on macOS only a moment after it was made.
#[cfg(unix)]
fn allowed(folder: &Path) -> io::Result<impl Fn(&Stream) -> bool + use<>> {
    use std::os::unix::fs::MetadataExt as _;
    let owner = fs::metadata(socket(folder))?.uid();
    Ok(move |other: &Stream| {
        let user = other.peer_creds().ok().and_then(|c| c.euid());
        is_owner(user, owner)
    })
}

#[cfg(unix)]
fn is_owner(user: Option<u32>, owner: u32) -> bool {
    user == Some(owner)
}

/// Others may only read from a pipe that does not say more, and asking needs writing.
#[cfg(windows)]
fn allowed(_: &Path) -> io::Result<impl Fn(&Stream) -> bool + use<>> {
    Ok(|_: &Stream| true)
}

#[cfg(unix)]
fn socket(folder: &Path) -> PathBuf {
    folder.join("paguri.sock")
}

#[cfg(unix)]
fn name(folder: &Path) -> io::Result<Name<'static>> {
    use interprocess::local_socket::{GenericFilePath, ToFsName as _};
    socket(folder).to_fs_name::<GenericFilePath>()
}

/// Whoever has the lock replaces the socket of a copy that was killed.
#[cfg(unix)]
fn listener(folder: &Path) -> io::Result<Listener> {
    use std::os::unix::fs::PermissionsExt as _;
    let options = ListenerOptions::new().name(name(folder)?);
    let listener = options.try_overwrite(true).create_tokio()?;
    fs::set_permissions(socket(folder), fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

/// All pipes are in one place, so its name has that of the folder.
#[cfg(windows)]
fn name(folder: &Path) -> io::Result<Name<'static>> {
    use interprocess::local_socket::{GenericNamespaced, ToNsName as _};
    let folder = folder.to_string_lossy().replace(['\\', '/', ':'], "-");
    format!("paguri-{folder}").to_ns_name::<GenericNamespaced>()
}

#[cfg(windows)]
fn listener(folder: &Path) -> io::Result<Listener> {
    ListenerOptions::new().name(name(folder)?).create_tokio()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commands() -> (Commands, mpsc::UnboundedReceiver<Command>) {
        let (sender, receiver) = mpsc::unbounded_channel();
        (Commands(sender), receiver)
    }

    #[tokio::test(start_paused = true)]
    async fn keys_have_twenty_seconds_to_come() {
        for (seconds, comes) in [(19, true), (21, false)] {
            let (commands, mut service) = commands();
            let asked = tokio::spawn(async move { hand_out(&commands, 7).await });
            let Some(Command::HandOut { session, answer }) = service.recv().await else {
                panic!("not asked");
            };
            assert_eq!(session, 7);
            sleep(Duration::from_secs(seconds)).await;
            let _ = answer.send(Err("why".into()));
            let answered = asked.await.unwrap();
            assert_eq!(answered.is_some(), comes, "{seconds}");
        }
    }

    #[test]
    fn a_question_that_waits_holds_up_no_other() {
        let folder = tempfile::tempdir().unwrap();
        let Ok(Claim::First(instance)) = claim(folder.path()) else {
            panic!("another one runs");
        };
        let (commands, mut service) = commands();
        instance.listen(commands);
        std::thread::scope(|scope| {
            let waiting = scope.spawn(|| keys(folder.path(), 7));
            let Some(Command::HandOut { answer, .. }) = service.blocking_recv() else {
                panic!("not asked");
            };
            assert!(matches!(claim(folder.path()), Ok(Claim::Shown)));
            assert!(matches!(service.blocking_recv(), Some(Command::Show)));
            assert!(!waiting.is_finished());
            answer.send(Ok("{}".to_owned().into())).unwrap();
            let keys = waiting.join().unwrap().unwrap();
            assert_eq!(keys.expose_secret(), "{}");
        });
    }

    #[test]
    fn an_answer_needs_the_number_of_this_start() {
        let folder = tempfile::tempdir().unwrap();
        let (one, other) = (proof(), proof());
        assert_eq!(one.len(), 32);
        assert_ne!(one, other);
        assert_eq!(proven(&format!("{one} ok"), folder.path()), None);
        fs::write(proof_file(folder.path()), "").unwrap();
        assert_eq!(proven(" ok", folder.path()), None);
        fs::write(proof_file(folder.path()), &one).unwrap();
        assert_eq!(
            proven(&format!("{one} ok {{}}"), folder.path()),
            Some("ok {}")
        );
        for answer in ["ok", " ok", &format!("{other} ok"), &one] {
            assert_eq!(proven(answer, folder.path()), None, "{answer}");
        }
    }

    #[tokio::test]
    async fn a_service_that_ended_answers_nothing() {
        let (commands, service) = commands();
        drop(service);
        assert!(hand_out(&commands, 7).await.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn only_the_user_may_ask() {
        assert!(is_owner(Some(501), 501));
        for other in [Some(502), Some(0), None] {
            assert!(!is_owner(other, 501), "{other:?}");
        }
    }
}
