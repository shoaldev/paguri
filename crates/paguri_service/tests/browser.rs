//! With a real browser and a page of its own: `cargo test -p paguri_service --test browser -- --ignored`.
//! It opens a small window for a moment. Nothing leaves the computer.

use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::time::Duration;

use paguri_service::Error;
use paguri_service::browser::{Browser as _, SystemBrowser};

const RESPONSE: &str = "PFJlc3BvbnNlLz4";

/// The first visit logs in with a cookie that ends with the browser, but the window is never sent
/// on. Later ones, once `sends` is set, send a long login.
fn page(sends: Arc<AtomicBool>, visits: Arc<AtomicUsize>) -> String {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/saml", server.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in server.incoming() {
            let mut stream = stream.unwrap();
            let mut request = vec![0; 16 * 1024];
            let length = stream.read(&mut request).unwrap_or(0);
            let request = String::from_utf8_lossy(&request[..length]).into_owned();
            let is_page = request.starts_with("GET /saml ");
            let known = request.contains("sid=1");
            let mut body = "<title>Example login</title><h1>Example Corp</h1>".to_owned();
            if is_page && known && sends.load(SeqCst) {
                let spaces = "&#10;".repeat(20_000);
                body += &format!(
                    "<form method=post action='https://signin.aws.amazon.com/saml'>\
                     <textarea name=SAMLResponse>{RESPONSE}{spaces}=</textarea></form>\
                     <script>document.forms[0].submit()</script>"
                );
            }
            let cookie = if is_page { "set-cookie: sid=1\r\n" } else { "" };
            let length = body.len();
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\ncontent-type: text/html\r\n{cookie}content-length: {length}\r\n\
                 connection: close\r\n\r\n{body}"
            );
            if is_page {
                visits.fetch_add(1, SeqCst);
            }
        }
    });
    url
}

/// How many processes have the folder in their command.
fn processes(folder: &std::path::Path) -> usize {
    let output = if cfg!(windows) {
        let script = "Get-CimInstance Win32_Process | Select-Object -Expand CommandLine";
        Command::new("powershell")
            .args(["-Command", script])
            .output()
    } else {
        Command::new("ps").args(["-Awwo", "args"]).output()
    };
    let output = String::from_utf8_lossy(&output.unwrap().stdout).into_owned();
    let folder = folder.to_string_lossy();
    output
        .lines()
        .filter(|l| l.contains(folder.as_ref()))
        .count()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "opens a window of an installed browser"]
async fn a_real_browser_hands_over_the_login() {
    let (sends, visits) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicUsize::new(0)),
    );
    let url = page(sends.clone(), visits.clone());
    let parent = tempfile::tempdir().unwrap();
    let folder = parent.path().join("7");
    let browser = SystemBrowser::default();
    let visited = async |count| {
        for _ in 0..200 {
            if visits.load(SeqCst) >= count {
                return tokio::time::sleep(Duration::from_millis(500)).await;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("the page was not opened")
    };

    let window = tokio::spawn(browser.open(&url, &folder));
    visited(1).await;
    browser.show(&url, &folder);
    visited(2).await;
    assert!(!window.is_finished());

    // Of another Paguri, which does not know about the window.
    let other = SystemBrowser::default();
    let time = Duration::from_secs(20);
    let error = other.response(&url, &folder, time).await.unwrap_err();
    assert_eq!(error, Error::LoginWindowOpen);

    // Continue: the window ends first.
    sends.store(true, SeqCst);
    window.abort();
    for _ in 0..3 {
        let response = browser.response(&url, &folder, time).await.unwrap();
        assert_eq!(response.roles(), Some(&[][..]));
    }

    // A page that wants the person.
    sends.store(false, SeqCst);
    let short = Duration::from_secs(3);
    let error = browser.response(&url, &folder, short).await.unwrap_err();
    assert_eq!(error, Error::LoginNotFinished);

    browser.forget(&folder).await.unwrap();
    assert!(!folder.exists());
    assert_eq!(processes(&folder), 0);
}
