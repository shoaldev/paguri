//! One copy of Paguri for each data folder (008, research R8). A second one would remove the entries of
//! the first from the AWS files, so it only asks that one to show its window.

use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use interprocess::local_socket::tokio::{Listener, Stream, prelude::*};
use interprocess::local_socket::{ListenerOptions, Name};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::runtime::Runtime;
use tokio::time::{Instant, sleep, timeout};

use crate::{Command, Commands, Error};

/// The other copy may be about to end.
const PATIENCE: Duration = Duration::from_secs(10);
const TRY_AGAIN: Duration = Duration::from_millis(100);
/// For the few bytes of a question or an answer.
const TALK: Duration = Duration::from_secs(1);
const QUESTION: &[u8] = b"show\n";
const ANSWER: &[u8] = b"ok\n";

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
    fs::create_dir_all(folder).map_err(failed)?;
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
                loop {
                    match listener.accept().await {
                        Ok(other) => {
                            let commands = commands.clone();
                            tokio::spawn(timeout(TALK, answer(other, commands)));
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
    let mut answer = [0; ANSWER.len()];
    (&other).read_exact(&mut answer).await?;
    Ok(answer == ANSWER)
}

async fn answer(other: Stream, commands: Commands) -> io::Result<()> {
    let mut question = [0; QUESTION.len()];
    (&other).read_exact(&mut question).await?;
    // A service that has ended shows nothing.
    if question == QUESTION && commands.0.send(Command::Show).is_ok() {
        (&other).write_all(ANSWER).await?;
        // Windows drops what was not read when the pipe closes.
        let _ = (&other).read(&mut [0]).await;
    }
    Ok(())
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
