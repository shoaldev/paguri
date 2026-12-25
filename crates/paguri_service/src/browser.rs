//! The browser of the person, with a profile that only Paguri uses: a window to log in, and the
//! login response without a window (012, research R1 to R5).

use std::collections::{HashMap, HashSet};
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::Stdio;
use std::sync::{Arc, Mutex as StdMutex, MutexGuard};
use std::time::Duration;

use paguri_aws::LoginResponse;
use paguri_core::file::make_folder;
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use serde_json::json;
use tokio::process::{Child, Command};
use tokio::sync::{Mutex, OwnedMutexGuard, oneshot};
use tokio::time::timeout;

use crate::Error;
use crate::tunnel::Tunnel;

/// Of the login window, small as that of Leapp.
const SIZE: &str = "--window-size=500,700";
/// A browser that was asked to end is killed after this long.
const TO_END: Duration = Duration::from_secs(10);
/// In the profile folder: the browser it belongs to.
const OWNER: &str = "paguri-browser";
/// Encrypted responses go to `…/saml/acs/<id>`.
const SAML: [&str; 2] = [
    "https://signin.aws.amazon.com/saml*",
    "https://*.signin.aws.amazon.com/saml*",
];

pub type Work<T> = Pin<Box<dyn Future<Output = Result<T, Error>> + Send>>;

/// Why the browser of a login window has ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    /// The page has sent a login to AWS, so the window was closed.
    LoggedIn,
    ByPerson,
}

/// `SystemBrowser`, or what a test answers. Each address has a folder of its own for the profile;
/// calls for the same one wait for each other. Dropping a call ends its browser.
pub trait Browser: Send + Sync {
    /// An ordinary window. It closes when a login is on its way to AWS, where that can be noticed.
    /// On macOS its browser does not end when the person closes the window.
    fn open(&self, url: &str, folder: &Path) -> Work<Closed>;

    /// The address again, in front, in the browser that `open` has started.
    fn show(&self, url: &str, folder: &Path);

    /// Without a window: what the page sends to AWS for a person who is logged in.
    fn response(&self, url: &str, folder: &Path, time: Duration) -> Work<LoginResponse>;

    /// Deletes the profile, and the login with it.
    fn forget(&self, folder: &Path) -> Work<()>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Chrome,
    Edge,
    Brave,
    Chromium,
}

impl Kind {
    const ALL: [Self; 4] = [Self::Chrome, Self::Edge, Self::Brave, Self::Chromium];

    /// In the answers of the systems about the default browser. "Chrome" is in none of the others.
    fn named_in(name: &str) -> Option<Self> {
        let name = name.to_lowercase();
        let words = ["chrome", "edge", "brave", "chromium"];
        let mut kinds = Self::ALL.into_iter().zip(words);
        kinds.find_map(|(kind, word)| name.contains(word).then_some(kind))
    }

    /// Where it usually is.
    fn places(
        self,
        os: &str,
        home: &Path,
        variable: &impl Fn(&str) -> Option<OsString>,
    ) -> Vec<PathBuf> {
        match os {
            "macos" => {
                let name = match self {
                    Self::Chrome => "Google Chrome",
                    Self::Edge => "Microsoft Edge",
                    Self::Brave => "Brave Browser",
                    Self::Chromium => "Chromium",
                };
                let app = format!("Applications/{name}.app/Contents/MacOS/{name}");
                vec![Path::new("/").join(&app), home.join(app)]
            }
            "windows" => {
                let program = match self {
                    Self::Chrome => r"Google\Chrome\Application\chrome.exe",
                    Self::Edge => r"Microsoft\Edge\Application\msedge.exe",
                    Self::Brave => r"BraveSoftware\Brave-Browser\Application\brave.exe",
                    Self::Chromium => r"Chromium\Application\chrome.exe",
                };
                let folders = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"];
                let folders = folders.into_iter().filter_map(variable);
                folders.map(|f| Path::new(&f).join(program)).collect()
            }
            _ => {
                let names: &[_] = match self {
                    Self::Chrome => &["google-chrome", "google-chrome-stable"],
                    Self::Edge => &["microsoft-edge", "microsoft-edge-stable"],
                    Self::Brave => &["brave-browser", "brave"],
                    Self::Chromium => &["chromium", "chromium-browser"],
                };
                let path = variable("PATH").unwrap_or_default();
                let folders = env::split_paths(&path).filter(|f| f.is_absolute());
                folders
                    .flat_map(|f| names.iter().map(move |name| f.join(name)))
                    .collect()
            }
        }
    }
}

/// How to ask the system for its default browser.
fn question(os: &str) -> (&'static str, &'static [&'static str]) {
    match os {
        "macos" => (
            "/usr/bin/defaults",
            &[
                "read",
                "com.apple.LaunchServices/com.apple.launchservices.secure",
                "LSHandlers",
            ],
        ),
        "windows" => (
            "reg",
            &[
                "query",
                r"HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice",
                "/v",
                "ProgId",
            ],
        ),
        _ => ("xdg-settings", &["get", "default-web-browser"]),
    }
}

/// The default browser, if it is one of ours and the answer is understood.
fn default(os: &str, answer: &str) -> Option<Kind> {
    if os != "macos" {
        return Kind::named_in(answer);
    }
    // One block for each handler; the one of all roles stands above the scheme.
    let (before, _) = answer.split_once("LSHandlerURLScheme = https;")?;
    let block = before.rsplit("LSHandlerURLScheme").next()?;
    let mut handlers = block.lines().rev();
    let handler = handlers.find_map(|line| {
        let value = line.trim().strip_prefix("LSHandlerRoleAll = ")?;
        (!value.contains("\"-\"")).then_some(value)
    });
    Kind::named_in(handler?)
}

fn find(
    os: &str,
    default: Option<Kind>,
    home: &Path,
    variable: impl Fn(&str) -> Option<OsString>,
    exists: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let kinds = default.into_iter().chain(Kind::ALL);
    let mut places = kinds.flat_map(|k| k.places(os, home, &variable));
    places.find(|place| exists(place))
}

/// Whether it is the address that a login for AWS is sent to.
fn is_saml(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let path = path.split('?').next().unwrap_or_default();
    let host = host.strip_suffix(":443").unwrap_or(host);
    let of_region = host.strip_suffix(".signin.aws.amazon.com");
    (host == "signin.aws.amazon.com" || of_region.is_some_and(|region| !region.contains('.')))
        && (path == "saml" || path.starts_with("saml/"))
}

type Turn = OwnedMutexGuard<()>;

/// An installed Chrome, Edge, Brave or Chromium.
#[derive(Clone, Default)]
pub struct SystemBrowser {
    /// Only one browser can use a folder at a time.
    turns: Arc<StdMutex<HashMap<PathBuf, Arc<Mutex<()>>>>>,
    /// Windows that were closed, and no login has come since. It may have been a mistake, so the
    /// next window waits for the person.
    doubtful: Arc<StdMutex<HashSet<PathBuf>>>,
}

impl SystemBrowser {
    async fn turn(&self, folder: &Path) -> Turn {
        let turn = {
            let mut turns = self.turns.lock().unwrap_or_else(|e| e.into_inner());
            turns.entry(folder.into()).or_default().clone()
        };
        turn.lock_owned().await
    }

    fn doubtful(&self) -> MutexGuard<'_, HashSet<PathBuf>> {
        self.doubtful.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// None: the person has to say when they have logged in.
    async fn tunnel(&self, folder: &Path) -> Option<(Tunnel, String)> {
        if self.doubtful().contains(folder) || has_proxy().await {
            return None;
        }
        let tunnel = Tunnel::new().await.ok()?;
        let switch = tunnel.switch().ok()?;
        Some((tunnel, switch))
    }
}

/// How to ask the system for its proxy.
fn proxy_question(os: &str) -> (&'static str, &'static [&'static str]) {
    match os {
        "macos" => ("/usr/sbin/scutil", &["--proxy"]),
        "windows" => (
            "reg",
            &[
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings",
            ],
        ),
        _ => ("gsettings", &["get", "org.gnome.system.proxy", "mode"]),
    }
}

fn names_proxy(os: &str, answer: &str) -> bool {
    let mut lines = answer.lines().map(|l| l.split_whitespace());
    match os {
        "macos" => lines.any(|mut words| {
            let name = words.next().unwrap_or_default();
            let kinds = [
                "HTTP",
                "HTTPS",
                "SOCKS",
                "ProxyAutoConfig",
                "ProxyAutoDiscovery",
            ];
            let is_switch = name
                .strip_suffix("Enable")
                .is_some_and(|k| kinds.contains(&k));
            is_switch && words.next_back() == Some("1")
        }),
        "windows" => lines.any(|mut words| match words.next() {
            Some("ProxyEnable") => words.next_back() != Some("0x0"),
            Some("AutoConfigURL") => true,
            _ => false,
        }),
        _ => !matches!(answer.trim(), "" | "'none'"),
    }
}

/// The switch of the tunnel takes the place of a proxy of the system, and the window may need that.
async fn has_proxy() -> bool {
    let os = env::consts::OS;
    if os == "linux" {
        let names = ["http_proxy", "https_proxy", "all_proxy", "auto_proxy"];
        let set = |name: &str| env::var_os(name).is_some_and(|value| !value.is_empty());
        if names.iter().any(|n| set(n) || set(&n.to_uppercase())) {
            return true;
        }
    }
    match ask(proxy_question(os)).await {
        Some(answer) => names_proxy(os, &answer),
        // Not every Linux has this program.
        None => os != "linux",
    }
}

/// Windows would look in the folder of Paguri first, where a download can have the same name.
fn of_system(program: &str) -> PathBuf {
    match env::var_os("SystemRoot") {
        Some(root) if cfg!(windows) => Path::new(&root)
            .join("System32")
            .join(format!("{program}.exe")),
        _ => program.into(),
    }
}

async fn ask((program, arguments): (&str, &[&str])) -> Option<String> {
    let mut question = Command::new(of_system(program));
    question
        .args(arguments)
        .stdin(Stdio::null())
        .kill_on_drop(true);
    without_console(&mut question);
    let answer = timeout(Duration::from_secs(5), question.output()).await;
    let answer = answer.ok()?.ok()?;
    Some(String::from_utf8_lossy(&answer.stdout).into_owned())
}

/// The program, looked for each time: it can be installed or removed while Paguri runs.
async fn program() -> Result<PathBuf, Error> {
    let os = env::consts::OS;
    let answer = ask(question(os)).await;
    let default = answer.and_then(|answer| default(os, &answer));
    let home = env::home_dir().unwrap_or_default();
    let found = find(os, default, &home, |name| env::var_os(name), Path::is_file);
    found.ok_or(Error::NoBrowser)
}

/// A folder of another browser is made anew: they do not understand each other's.
fn prepare(folder: &Path, program: &Path) -> Result<(), Error> {
    let owner = folder.join(OWNER);
    let program = program.to_string_lossy();
    if fs::read_to_string(&owner).is_ok_and(|o| o == program) {
        return Ok(());
    }
    delete(folder)?;
    make_folder(folder)?;
    let written = fs::write(&owner, program.as_bytes());
    written.map_err(|e| not_writable(folder, &e))
}

fn delete(folder: &Path) -> Result<(), Error> {
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(not_writable(folder, &error)),
        _ => Ok(()),
    }
}

fn not_writable(folder: &Path, error: &io::Error) -> Error {
    let (path, kind) = (folder.into(), error.kind());
    paguri_core::Error::NotWritable { path, kind }.into()
}

/// What each start has in common. Nothing here hides how the browser was started.
fn arguments(folder: &Path) -> [OsString; 3] {
    let mut profile = OsString::from("--user-data-dir=");
    profile.push(folder);
    [
        profile,
        "--no-first-run".into(),
        "--no-default-browser-check".into(),
    ]
}

fn window(program: &Path, url: &str, folder: &Path, tunnel: Option<&str>) -> io::Result<Child> {
    Command::new(program)
        .args(arguments(folder))
        .arg(SIZE)
        .args(tunnel)
        .arg(format!("--app={url}"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
}

/// So that it can still write its cookies.
async fn end(child: Child) {
    if let Some(id) = child.id() {
        let id = id.to_string();
        let mut command = if cfg!(windows) {
            let mut command = Command::new(of_system("taskkill"));
            command.args(["/PID", &id]);
            command
        } else {
            let mut command = Command::new("/bin/kill");
            command.args(["-TERM", &id]);
            command
        };
        without_console(&mut command);
        let command = command.stdin(Stdio::null()).stdout(Stdio::null());
        let _ = command.stderr(Stdio::null()).status().await;
    }
    ended(child).await;
}

async fn ended(mut child: Child) {
    if timeout(TO_END, child.wait()).await.is_err() {
        let _ = child.kill().await;
    }
}

#[cfg(windows)]
fn without_console(command: &mut Command) {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn without_console(_: &mut Command) {}

impl Browser for SystemBrowser {
    fn open(&self, url: &str, folder: &Path) -> Work<Closed> {
        let (browser, url, folder) = (self.clone(), url.to_owned(), folder.to_owned());
        Box::pin(async move {
            // A task of its own, so that the browser is ended politely also when nobody waits.
            let (_waits, dropped) = oneshot::channel::<()>();
            let work = tokio::spawn(async move {
                let waiting = async {
                    let turn = browser.turn(&folder).await;
                    let program = program().await?;
                    prepare(&folder, &program)?;
                    Ok::<_, Error>((turn, program))
                };
                let mut dropped = dropped;
                let (_turn, program) = tokio::select! {
                    ready = waiting => ready?,
                    _ = &mut dropped => return Ok(Closed::ByPerson),
                };
                let (tunnel, switch) = browser.tunnel(&folder).await.unzip();
                let child = window(&program, &url, &folder, switch.as_deref());
                let mut child = child.map_err(|_| Error::NoBrowser)?;
                let login = async {
                    match tunnel {
                        Some(tunnel) => tunnel.login().await,
                        None => std::future::pending().await,
                    }
                };
                let closed = tokio::select! {
                    _ = child.wait() => return Ok(Closed::ByPerson),
                    () = login => Closed::LoggedIn,
                    _ = dropped => Closed::ByPerson,
                };
                end(child).await;
                if closed == Closed::LoggedIn {
                    browser.doubtful().insert(folder);
                }
                Ok(closed)
            });
            work.await.unwrap_or(Err(Error::NoBrowser))
        })
    }

    fn show(&self, url: &str, folder: &Path) {
        let (url, folder) = (url.to_owned(), folder.to_owned());
        tokio::spawn(async move {
            // It hands the address over to the one that runs, and ends.
            if let Ok(program) = program().await
                && let Ok(child) = window(&program, &url, &folder, None)
            {
                ended(child).await;
            }
        });
    }

    fn response(&self, url: &str, folder: &Path, time: Duration) -> Work<LoginResponse> {
        let (browser, url, folder) = (self.clone(), url.to_owned(), folder.to_owned());
        Box::pin(async move {
            let (_waits, mut dropped) = oneshot::channel::<()>();
            let work = tokio::spawn(async move {
                let waiting = async {
                    let turn = browser.turn(&folder).await;
                    let program = program().await?;
                    prepare(&folder, &program)?;
                    Ok::<_, Error>((turn, program))
                };
                let (_turn, program) = tokio::select! {
                    ready = waiting => ready?,
                    _ = &mut dropped => return Err(Error::LoginNotFinished),
                };
                let started = pipe::start(&program, &folder);
                let (child, mut pipe) = started.map_err(|_| Error::NoBrowser)?;
                let form = tokio::select! {
                    form = timeout(time, form(&mut pipe, &url)) => form,
                    _ = dropped => Ok(Err(Error::LoginNotFinished)),
                };
                pipe.send(&message(0, "Browser.close", &json!({}))).await;
                ended(child).await;
                let form = form.unwrap_or(Err(Error::LoginNotFinished))?;
                browser.doubtful().remove(&folder);
                Ok(LoginResponse::from_form(form.expose_secret())?)
            });
            work.await.unwrap_or(Err(Error::NoBrowser))
        })
    }

    fn forget(&self, folder: &Path) -> Work<()> {
        let (browser, folder) = (self.clone(), folder.to_owned());
        Box::pin(async move {
            let _turn = browser.turn(&folder).await;
            delete(&folder)
        })
    }
}

/// What the browser says. Everything else in a message is left out.
#[derive(Deserialize)]
struct Said {
    method: Option<String>,
    #[serde(default)]
    params: Paused,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Paused {
    request_id: Option<String>,
    request: Option<Request>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Request {
    url: String,
    method: String,
    post_data: Option<SecretString>,
}

fn message(id: u32, method: &str, params: &serde_json::Value) -> Vec<u8> {
    let message = json!({"id": id, "method": method, "params": params});
    let mut message = message.to_string().into_bytes();
    message.push(0);
    message
}

/// Messages end with a zero, and may come in parts.
#[derive(Default)]
struct Messages {
    rest: Vec<u8>,
    seen: usize,
}

impl Messages {
    fn add(&mut self, part: &[u8]) {
        self.rest.extend_from_slice(part);
    }

    fn next(&mut self) -> Option<Vec<u8>> {
        let end = self.rest[self.seen..].iter().position(|b| *b == 0);
        let Some(end) = end.map(|end| self.seen + end) else {
            self.seen = self.rest.len();
            return None;
        };
        let after = self.rest.split_off(end + 1);
        let mut message = std::mem::replace(&mut self.rest, after);
        message.pop();
        self.seen = 0;
        Some(message)
    }
}

/// Opens the address and waits for the request with the login. No page is looked at.
async fn form(pipe: &mut pipe::Pipe, url: &str) -> Result<SecretString, Error> {
    let patterns = SAML.map(|p| json!({"urlPattern": p}));
    let hold = message(1, "Fetch.enable", &json!({"patterns": patterns}));
    pipe.send(&hold).await;
    let open = message(2, "Target.createTarget", &json!({"url": url}));
    pipe.send(&open).await;
    let mut messages = Messages::default();
    let mut answered = false;
    while let Some(part) = pipe.read().await {
        messages.add(&part);
        while let Some(text) = messages.next() {
            answered = true;
            let Ok(said) = serde_json::from_slice::<Said>(&text) else {
                continue;
            };
            if said.method.as_deref() != Some("Fetch.requestPaused") {
                continue;
            }
            let (Some(id), Some(request)) = (said.params.request_id, said.params.request) else {
                continue;
            };
            let login = request.method == "POST" && is_saml(&request.url);
            if !login {
                let go_on = message(3, "Fetch.continueRequest", &json!({"requestId": id}));
                pipe.send(&go_on).await;
                continue;
            }
            // AWS gets it from Paguri.
            let drop = json!({"requestId": id, "errorReason": "Aborted"});
            pipe.send(&message(3, "Fetch.failRequest", &drop)).await;
            return request.post_data.ok_or(Error::LoginNotFinished);
        }
    }
    // Another browser has the folder: this one handed over to it without a word.
    Err(if answered {
        Error::LoginNotFinished
    } else {
        Error::LoginWindowOpen
    })
}

/// The way to talk to a browser that no other program can use.
mod pipe {
    use super::*;

    const WITHOUT_WINDOW: [&str; 2] = [
        "--headless=new",
        // Keeps cookies that end with the browser.
        "--restore-last-session",
    ];

    pub(super) struct Pipe {
        send: SendEnd,
        read: ReadEnd,
    }

    #[cfg(unix)]
    type SendEnd = tokio::process::ChildStdin;
    #[cfg(unix)]
    type ReadEnd = tokio::process::ChildStdout;

    /// The browser reads from the file 3 and writes to the file 4.
    #[cfg(unix)]
    pub(super) fn start(program: &Path, folder: &Path) -> io::Result<(Child, Pipe)> {
        const PUT_IN_PLACE: &str =
            r#"exec "$0" "$@" 3<&0 4>&1 0</dev/null 1>/dev/null 2>/dev/null"#;
        let mut child = Command::new("/bin/sh")
            .args(["-c", PUT_IN_PLACE])
            .arg(program)
            .args(arguments(folder))
            .args(WITHOUT_WINDOW)
            .arg("--remote-debugging-pipe")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let ends = child.stdin.take().zip(child.stdout.take());
        let (send, read) = ends.ok_or(io::ErrorKind::BrokenPipe)?;
        Ok((child, Pipe { send, read }))
    }

    #[cfg(unix)]
    impl Pipe {
        /// A browser that has ended is noticed by `read`.
        pub(super) async fn send(&mut self, message: &[u8]) {
            use tokio::io::AsyncWriteExt as _;
            let _ = self.send.write_all(message).await;
        }

        /// None: the browser has ended.
        pub(super) async fn read(&mut self) -> Option<Vec<u8>> {
            use tokio::io::AsyncReadExt as _;
            let mut part = Vec::with_capacity(64 * 1024);
            let read = self.read.read_buf(&mut part).await;
            read.is_ok_and(|n| n > 0).then_some(part)
        }
    }

    #[cfg(windows)]
    type SendEnd = std::fs::File;
    #[cfg(windows)]
    type ReadEnd = tokio::sync::mpsc::Receiver<Vec<u8>>;

    /// The browser is told the numbers of its ends.
    #[cfg(windows)]
    pub(super) fn start(program: &Path, folder: &Path) -> io::Result<(Child, Pipe)> {
        use std::io::Read as _;
        use std::os::windows::io::{AsRawHandle as _, OwnedHandle};

        let (send, theirs_in) = interprocess::unnamed_pipe::pipe()?;
        let (theirs_out, read) = interprocess::unnamed_pipe::pipe()?;
        // Copies are not inherited. If the browser had our ends too, it would not notice our end.
        let ours = |handle: OwnedHandle| handle.try_clone().map(std::fs::File::from);
        let (send, mut read) = (ours(send.into())?, ours(read.into())?);
        let (theirs_in, theirs_out) = (OwnedHandle::from(theirs_in), OwnedHandle::from(theirs_out));
        let number = |handle: &OwnedHandle| handle.as_raw_handle() as usize;
        let numbers = format!("{},{}", number(&theirs_in), number(&theirs_out));
        let child = Command::new(program)
            .args(arguments(folder))
            .args(WITHOUT_WINDOW)
            .arg("--remote-debugging-pipe")
            .arg(format!("--remote-debugging-io-pipes={numbers}"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()?;
        let (parts, received) = tokio::sync::mpsc::channel(16);
        // These pipes can only be waited for by a thread.
        std::thread::spawn(move || {
            let mut part = vec![0; 64 * 1024];
            while let Ok(length @ 1..) = read.read(&mut part) {
                if parts.blocking_send(part[..length].to_vec()).is_err() {
                    break;
                }
            }
        });
        let read = received;
        Ok((child, Pipe { send, read }))
    }

    #[cfg(windows)]
    impl Pipe {
        pub(super) async fn send(&mut self, message: &[u8]) {
            use std::io::Write as _;
            // A few hundred bytes: they fit without waiting.
            let _ = self.send.write_all(message);
        }

        pub(super) async fn read(&mut self) -> Option<Vec<u8>> {
            self.read.recv().await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HANDLERS: &str = r#"(
        {
        LSHandlerPreferredVersions =         {
            LSHandlerRoleAll = "-";
        };
        LSHandlerRoleAll = "org.mozilla.firefox";
        LSHandlerURLScheme = http;
    },
        {
        LSHandlerPreferredVersions =         {
            LSHandlerRoleAll = "-";
        };
        LSHandlerRoleAll = "com.brave.browser";
        LSHandlerURLScheme = https;
    },
        {
        LSHandlerRoleAll = "com.google.chrome";
        LSHandlerURLScheme = mailto;
    }
)"#;

    #[test]
    fn the_default_browser_is_understood() {
        assert_eq!(default("macos", HANDLERS), Some(Kind::Brave));
        let other = |name| HANDLERS.replace("com.brave.browser", name);
        assert_eq!(
            default("macos", &other("com.google.chrome")),
            Some(Kind::Chrome)
        );
        assert_eq!(
            default("macos", &other("com.microsoft.edgemac")),
            Some(Kind::Edge)
        );
        assert_eq!(default("macos", &other("com.apple.safari")), None);
        assert_eq!(default("macos", "()"), None);
        for (os, answer, expected) in [
            (
                "windows",
                "    ProgId    REG_SZ    ChromeHTML\r\n",
                Some(Kind::Chrome),
            ),
            (
                "windows",
                "    ProgId    REG_SZ    MSEdgeHTM\r\n",
                Some(Kind::Edge),
            ),
            (
                "windows",
                "    ProgId    REG_SZ    BraveHTML\r\n",
                Some(Kind::Brave),
            ),
            (
                "windows",
                "    ProgId    REG_SZ    FirefoxURL-308046B0AF4A39CB\r\n",
                None,
            ),
            ("linux", "google-chrome.desktop\n", Some(Kind::Chrome)),
            (
                "linux",
                "org.chromium.Chromium.desktop\n",
                Some(Kind::Chromium),
            ),
            ("linux", "firefox.desktop\n", None),
            ("linux", "", None),
        ] {
            assert_eq!(default(os, answer), expected, "{answer}");
        }
    }

    #[test]
    fn a_proxy_of_the_system_is_noticed() {
        let mac = |line: &str| format!("<dictionary> {{\n  FTPPassive : 1\n  {line}\n}}\n");
        let windows = |line: &str| format!("\r\nHKEY_CURRENT_USER\\…\r\n    {line}\r\n");
        for (os, answer, expected) in [
            ("macos", mac(""), false),
            ("macos", mac("HTTPSEnable : 0"), false),
            ("macos", mac("HTTPSEnable : 1"), true),
            ("macos", mac("ProxyAutoConfigEnable : 1"), true),
            ("windows", windows("ProxyEnable    REG_DWORD    0x0"), false),
            ("windows", windows("ProxyEnable    REG_DWORD    0x1"), true),
            (
                "windows",
                windows("AutoConfigURL    REG_SZ    http://example.com/a.pac"),
                true,
            ),
            ("linux", "'none'\n".into(), false),
            ("linux", String::new(), false),
            ("linux", "'manual'\n".into(), true),
        ] {
            assert_eq!(names_proxy(os, &answer), expected, "{answer}");
        }
    }

    #[test]
    fn the_default_browser_comes_first() {
        let home = Path::new("/home/a");
        let none = |_: &str| None;
        let all = |_: &Path| true;
        let edge = find("macos", Some(Kind::Edge), home, none, all).unwrap();
        assert!(edge.ends_with("Microsoft Edge"));
        let chrome = find("macos", None, home, none, all).unwrap();
        assert!(chrome.ends_with("Google Chrome"));
        // The default one was removed, or is somewhere else.
        let brave = |path: &Path| path.ends_with("Brave Browser") && path.starts_with(home);
        let found = find("macos", Some(Kind::Edge), home, none, brave).unwrap();
        assert!(found.starts_with("/home/a/Applications"));
        assert!(find("macos", Some(Kind::Chrome), home, none, |_| false).is_none());
    }

    #[test]
    fn each_system_has_its_places() {
        let home = Path::new("/home/a");
        let variable = |name: &str| match name {
            "PATH" => env::join_paths(["/usr/bin", "bin", "/snap/bin"]).ok(),
            "LOCALAPPDATA" => Some("local".into()),
            _ => None,
        };
        if cfg!(unix) {
            let linux = Kind::Chromium.places("linux", home, &variable);
            assert_eq!(linux.len(), 4, "a relative folder does not count");
            assert_eq!(linux[0], Path::new("/usr/bin/chromium"));
        }
        for kind in Kind::ALL {
            assert_eq!(kind.places("windows", home, &variable).len(), 1);
            assert_eq!(kind.places("macos", home, &variable).len(), 2);
        }
    }

    #[test]
    fn only_the_saml_address_of_aws_counts() {
        for url in [
            "https://signin.aws.amazon.com/saml",
            "https://signin.aws.amazon.com:443/saml?a=b",
            "https://signin.aws.amazon.com/saml/acs/SAMLSP0",
            "https://ap-southeast-1.signin.aws.amazon.com/saml",
        ] {
            assert!(is_saml(url), "{url}");
        }
        for url in [
            "http://signin.aws.amazon.com/saml",
            "https://signin.aws.amazon.com/samlx",
            "https://signin.aws.amazon.com/",
            "https://signin.aws.amazon.com",
            "https://signin.aws.amazon.com.example.com/saml",
            "https://example.com/.signin.aws.amazon.com/saml",
            "https://a.b.signin.aws.amazon.com/saml",
            "https://xsignin.aws.amazon.com/saml",
        ] {
            assert!(!is_saml(url), "{url}");
        }
    }

    #[test]
    fn messages_come_in_parts() {
        let mut messages = Messages::default();
        messages.add(b"{\"a\"");
        assert_eq!(messages.next(), None);
        messages.add(b":1}\0{}\0{\"b");
        assert_eq!(messages.next().unwrap(), b"{\"a\":1}");
        assert_eq!(messages.next().unwrap(), b"{}");
        assert_eq!(messages.next(), None);
        let long = vec![b'x'; 200_000];
        messages.add(&long);
        assert_eq!(messages.next(), None);
        messages.add(b"\0");
        assert_eq!(messages.next().unwrap().len(), long.len() + 3);
    }

    #[test]
    fn a_folder_belongs_to_one_browser() {
        let parent = tempfile::tempdir().unwrap();
        let folder = parent.path().join("saml").join("7");
        prepare(&folder, Path::new("/a/chrome")).unwrap();
        fs::write(folder.join("Cookies"), "x").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(&folder).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        prepare(&folder, Path::new("/a/chrome")).unwrap();
        assert!(folder.join("Cookies").exists());
        prepare(&folder, Path::new("/a/edge")).unwrap();
        assert!(!folder.join("Cookies").exists(), "made anew");
        delete(&folder).unwrap();
        assert!(!folder.exists());
        delete(&folder).unwrap();
    }
}
