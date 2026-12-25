//! A stand-in for AWS and a keychain in memory.

// Not every test uses all of it.
#![allow(dead_code)]

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use paguri_aws::stand_in::{Answer, Request};
use paguri_aws::{Client, LoginResponse};
use paguri_core::aws_files::Paths;
use paguri_core::keys::Keys;
use paguri_core::profile::ProfileName;
use paguri_core::session::{LoginRole, SessionKind, State};
use paguri_core::workspace::Store;
use paguri_service::browser::{Browser, Closed, Work};
use paguri_service::iam::Iam;
use paguri_service::keychain::Keychain;
use paguri_service::saml::Saml;
use paguri_service::sso::Sso;
use paguri_service::{Command, Config, Error, Event, Service};
use secrecy::{ExposeSecret, SecretString};
use serde_json::json;
use tokio::sync::{Notify, mpsc};
use tokio::time::Instant;

pub const ACCOUNT: &str = "111122223333";
pub const ROLE: &str = "ReadOnlyAccess";
pub const HOUR: u64 = 3600;
/// In the request that extends a sign-in.
pub const REFRESH: &str = r#""grantType":"refresh_token""#;

/// What outlives a restart: the keychain. None: it is locked.
#[derive(Clone)]
pub struct Memory(Arc<Mutex<Option<HashMap<String, String>>>>);

impl Memory {
    fn with<T>(&self, work: impl FnOnce(&mut HashMap<String, String>) -> T) -> Result<T, Error> {
        let mut entries = self.0.lock().unwrap();
        entries.as_mut().map(work).ok_or(Error::KeychainUnavailable)
    }

    pub fn len(&self) -> usize {
        self.with(|e| e.len()).unwrap()
    }

    /// Gives what was in it.
    pub fn lock(&self) -> HashMap<String, String> {
        self.0.lock().unwrap().take().unwrap()
    }

    pub fn unlock(&self, entries: HashMap<String, String>) {
        *self.0.lock().unwrap() = Some(entries);
    }
}

impl Keychain for Memory {
    fn read(&self, name: &str) -> Result<Option<SecretString>, Error> {
        self.with(|e| e.get(name).cloned().map(SecretString::from))
    }

    fn write(&self, name: &str, value: &SecretString) -> Result<(), Error> {
        self.with(|e| _ = e.insert(name.into(), value.expose_secret().into()))
    }

    fn delete(&self, name: &str) -> Result<(), Error> {
        self.with(|e| _ = e.remove(name))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Person {
    Allows,
    Denies,
    /// Has not answered in the browser yet.
    Waits,
}

/// AWS as one test wants it.
#[derive(Clone)]
pub struct Behavior {
    /// How long a token lives.
    pub life: u64,
    pub extends: bool,
    pub online: bool,
    pub person: Person,
    pub portal: bool,
    /// Name of the account, its number, role.
    pub roles: Vec<(&'static str, &'static str, &'static str)>,
    /// AWS is busy when it is asked for the roles of this account.
    pub busy: Option<&'static str>,
    /// Tokens up to this one do not work any more.
    pub revoked: usize,
    tokens: usize,
}

/// The clock of the computer: that of Tokio, and what a test adds.
#[derive(Clone)]
pub struct Clock {
    start: (SystemTime, Instant),
    slept: Arc<Mutex<Duration>>,
}

impl Clock {
    pub fn now(&self) -> SystemTime {
        self.start.0 + self.start.1.elapsed() + *self.slept.lock().unwrap()
    }

    pub fn sleep(&self, time: Duration) {
        *self.slept.lock().unwrap() += time;
    }
}

pub struct Aws {
    pub keychain: Memory,
    pub clock: Clock,
    behavior: Arc<Mutex<Behavior>>,
    pub asked: Arc<Mutex<Vec<Request>>>,
}

impl Aws {
    /// Call it inside of a runtime.
    pub fn new(life: u64, extends: bool) -> Self {
        let behavior = Behavior {
            life,
            extends,
            online: true,
            person: Person::Allows,
            portal: true,
            roles: vec![("Shop Production", ACCOUNT, ROLE)],
            busy: None,
            revoked: 0,
            tokens: 0,
        };
        let clock = Clock {
            start: (SystemTime::now(), Instant::now()),
            slept: Arc::default(),
        };
        Self {
            keychain: Memory(Arc::new(Mutex::new(Some(HashMap::new())))),
            clock,
            behavior: Arc::new(Mutex::new(behavior)),
            asked: Arc::default(),
        }
    }

    /// The app after a start.
    pub fn sso(&self) -> Sso {
        let (behavior, asked) = (self.behavior.clone(), self.asked.clone());
        let clock = self.clock.clone();
        let sso = Sso::new(self.keychain.clone(), move |region| {
            let (behavior, asked) = (behavior.clone(), asked.clone());
            let clock = clock.clone();
            Client::stand_in(region, move |request| {
                let answer = answer(&mut behavior.lock().unwrap(), &request, clock.now());
                asked.lock().unwrap().push(request);
                async { answer }
            })
        });
        let clock = self.clock.clone();
        sso.with_clock(move || clock.now())
    }

    pub fn change<T>(&self, change: impl FnOnce(&mut Behavior) -> T) -> T {
        change(&mut self.behavior.lock().unwrap())
    }

    pub fn asked_for(&self, what: &str) -> usize {
        let asked = self.asked.lock().unwrap();
        let of_kind = asked.iter();
        of_kind
            .filter(|r| r.url.contains(what) || r.body.contains(what))
            .count()
    }
}

fn answer(aws: &mut Behavior, request: &Request, now: SystemTime) -> Answer {
    let has = |what| request.url.contains(what);
    let refuse = |status, name| {
        // Something else than JSON would not be recognized.
        Answer::Error(status, name, r#"{"message":"HIDDEN"}"#.into())
    };
    let token = request.access_token.as_deref();
    let token = token.and_then(|t| t.strip_prefix("HIDDEN-a")?.parse::<usize>().ok());
    let in_an_hour = now + Duration::from_secs(HOUR);
    let in_an_hour = in_an_hour.duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
    let extending = request.body.contains(REFRESH);
    let body = match () {
        () if !aws.online => return Answer::NoConnection,
        () if token.is_some_and(|t| t <= aws.revoked) => {
            return refuse(401, "UnauthorizedException");
        }
        () if has("/client/register") => json!({"clientId": "id", "clientSecret": "HIDDEN-c"}),
        () if has("/device_authorization") && !aws.portal => {
            return refuse(400, "InvalidRequestException");
        }
        () if has("/device_authorization") => json!({
            "deviceCode": "HIDDEN-d", "userCode": "KQWX-PLMD", "interval": 1, "expiresIn": 600,
            "verificationUriComplete": "https://example.awsapps.com/start/#/device",
        }),
        () if extending && !aws.extends => return refuse(400, "InvalidGrantException"),
        () if has("/token") && !extending && aws.person == Person::Denies => {
            return refuse(400, "AccessDeniedException");
        }
        () if has("/token") && !extending && aws.person == Person::Waits => {
            return refuse(400, "AuthorizationPendingException");
        }
        () if has("/token") => {
            aws.tokens += 1;
            // Its end is counted from the clock of the system, not from that of the test.
            let ahead = now.duration_since(SystemTime::now()).unwrap_or_default();
            let life = if extending { HOUR } else { aws.life };
            json!({
                "accessToken": format!("HIDDEN-a{}", aws.tokens),
                "expiresIn": life + ahead.as_secs(),
                "refreshToken": aws.extends.then_some("HIDDEN-r"),
            })
        }
        () if has("/assignment/accounts") => {
            let mut accounts: Vec<_> = aws.roles.iter().map(|(name, id, _)| (id, name)).collect();
            accounts.dedup();
            let account = |(id, name)| json!({"accountId": id, "accountName": name});
            json!({"accountList": accounts.into_iter().map(account).collect::<Vec<_>>()})
        }
        () if has("/assignment/roles") => {
            if aws.busy.is_some_and(has) {
                return refuse(429, "TooManyRequestsException");
            }
            let roles = aws.roles.iter().filter(|(_, id, _)| has(id));
            let roles: Vec<_> = roles.map(|(.., role)| json!({"roleName": role})).collect();
            json!({ "roleList": roles })
        }
        () if has("/federation/credentials") => json!({"roleCredentials": {
            "accessKeyId": "ASIAEXAMPLE", "secretAccessKey": "HIDDEN-k",
            "sessionToken": "HIDDEN-t", "expiration": in_an_hour,
        }}),
        () if has("/logout") => json!({}),
        () => panic!("{request:?}"),
    };
    Answer::Ok(body.to_string())
}

pub const PAGE: &str = "https://login.example.com/saml/aws";
const PROVIDER: &str = "arn:aws:iam::111122223333:saml-provider/Example";

/// The ARN of a role in the test account.
pub fn role(name: &str) -> LoginRole {
    LoginRole {
        role_arn: format!("arn:aws:iam::{ACCOUNT}:role/{name}"),
        provider_arn: PROVIDER.into(),
    }
}

/// A company whose people log in on its own page, the browser that shows it, and AWS behind it.
#[derive(Clone)]
pub struct Company(Arc<Mutex<Page>>, Clock);

pub struct Page {
    /// The browser profile has a login that is valid.
    pub logged_in: bool,
    /// None: only AWS can read them.
    pub roles: Option<Vec<LoginRole>>,
    pub browser: bool,
    /// Whether AWS can be reached.
    pub online: bool,
    /// The name of the error with which AWS refuses.
    pub refuses: Option<&'static str>,
    pub deletes: bool,
    /// Windows that were opened, that are open, and that were asked for again.
    pub windows: usize,
    pub open: usize,
    pub shown: usize,
    /// Browsers without a window: how many were started, and how many run.
    pub silent: usize,
    pub running: usize,
    pub forgotten: usize,
    pub asked: Vec<Request>,
    /// What `close_window` tells.
    pub why: Closed,
    closed: Arc<Notify>,
    turn: Arc<tokio::sync::Mutex<()>>,
}

impl Company {
    pub fn new(aws: &Aws) -> Self {
        let page = Page {
            logged_in: false,
            roles: Some(vec![role("Developer"), role("ReadOnly")]),
            browser: true,
            online: true,
            refuses: None,
            deletes: true,
            windows: 0,
            open: 0,
            shown: 0,
            silent: 0,
            running: 0,
            forgotten: 0,
            asked: Vec::new(),
            why: Closed::ByPerson,
            closed: Arc::default(),
            turn: Arc::default(),
        };
        Self(Arc::new(Mutex::new(page)), aws.clock.clone())
    }

    pub fn page(&self) -> std::sync::MutexGuard<'_, Page> {
        self.0.lock().unwrap()
    }

    /// The process of the browser ends with its window, as on Windows and Linux.
    pub fn close_window(&self) {
        self.page().closed.notify_waiters();
    }

    pub fn saml(&self, folder: &Path) -> Saml {
        let (page, clock) = (self.0.clone(), self.1.clone());
        let connect = move |region: &str| {
            let (page, clock) = (page.clone(), clock.clone());
            Client::stand_in(region, move |request| {
                let mut page = page.lock().unwrap();
                // Without a login it only asks whether AWS is there.
                let login = request.body.contains("SAMLAssertion=");
                if login {
                    page.asked.push(request);
                }
                let answer = match page.refuses {
                    _ if !page.online => Answer::NoConnection,
                    _ if !login => Answer::Error(400, "ValidationError", String::new()),
                    Some("") => Answer::NoConnection,
                    Some(code) => Answer::Error(
                        400,
                        code,
                        format!(
                            "<ErrorResponse><Error><Code>{code}</Code><Message>HIDDEN</Message></Error></ErrorResponse>"
                        ),
                    ),
                    None => Answer::Ok(sts_keys("AssumeRoleWithSAML", clock.now(), HOUR)),
                };
                async { answer }
            })
        };
        Saml::new(self.clone(), connect, folder)
    }
}

/// For tests that have no company.
pub fn saml() -> Saml {
    Company::new(&Aws::new(0, false)).saml(Path::new("unused"))
}

/// STS for the keys of users and chained sessions.
#[derive(Clone)]
pub struct Sts {
    state: Arc<Mutex<StsState>>,
    clock: Clock,
    keychain: Memory,
}

pub struct StsState {
    /// What the MFA device shows. Used up by the request that has it.
    pub code: Option<&'static str>,
    /// A call and the name of the error with which AWS refuses it.
    pub refuses: Option<(&'static str, &'static str)>,
    /// Whether AWS opens the web console.
    pub console: bool,
    pub asked: Vec<Request>,
}

impl Sts {
    pub fn new(aws: &Aws) -> Self {
        let state = StsState {
            code: None,
            refuses: None,
            console: true,
            asked: Vec::new(),
        };
        Self {
            state: Arc::new(Mutex::new(state)),
            clock: aws.clock.clone(),
            keychain: aws.keychain.clone(),
        }
    }

    pub fn state(&self) -> std::sync::MutexGuard<'_, StsState> {
        self.state.lock().unwrap()
    }

    pub fn asked_for(&self, what: &str) -> usize {
        let asked = &self.state().asked;
        asked.iter().filter(|r| r.body.contains(what)).count()
    }

    /// The person on this computer is Ada.
    pub fn iam(&self) -> Iam {
        let (state, clock) = (self.state.clone(), self.clock.clone());
        let connect = move |region: &str| {
            let (state, clock) = (state.clone(), clock.clone());
            Client::stand_in(region, move |request| {
                let answer = sts_answer(&mut state.lock().unwrap(), &request, clock.now());
                state.lock().unwrap().asked.push(request);
                async move {
                    // As long as a person needs to press Cancel.
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    answer
                }
            })
        };
        let clock = self.clock.clone();
        Iam::new(self.keychain.clone(), connect, "Ada L").with_clock(move || clock.now())
    }
}

fn sts_answer(state: &mut StsState, request: &Request, now: SystemTime) -> Answer {
    let refuse = |code: &'static str| {
        let body = format!(
            "<ErrorResponse><Error><Code>{code}</Code><Message>HIDDEN</Message></Error></ErrorResponse>"
        );
        Answer::Error(403, code, body)
    };
    let has = |what: &str| request.body.contains(what);
    if has("Action=getSigninToken&") {
        return match state.console {
            true => Answer::Ok(r#"{"SigninToken":"HIDDEN-console"}"#.into()),
            false => Answer::Error(400, "", "HIDDEN".into()),
        };
    }
    if let Some((call, code)) = state.refuses
        && has(&format!("Action={call}&"))
    {
        return refuse(code);
    }
    if has("Action=AssumeRole&") {
        return Answer::Ok(sts_keys("AssumeRole", now, HOUR));
    }
    assert!(has("Action=GetSessionToken&"), "{request:?}");
    if has("TokenCode=") {
        let right = state.code.take_if(|code| has(&format!("TokenCode={code}")));
        if right.is_none() {
            return refuse("AccessDenied");
        }
    }
    Answer::Ok(sts_keys("GetSessionToken", now, 12 * HOUR))
}

/// For tests that have no users.
pub fn iam() -> Iam {
    Sts::new(&Aws::new(0, false)).iam()
}

fn sts_keys(call: &str, now: SystemTime, life: u64) -> String {
    let end = now + Duration::from_secs(life);
    let seconds = end.duration_since(UNIX_EPOCH).unwrap().as_secs();
    // Days since 1970 to a date, after Howard Hinnant.
    let (days, time) = ((seconds / 86400) as i64 + 719_468, seconds % 86400);
    let era = days / 146_097;
    let of_era = days % 146_097;
    let year = (of_era - of_era / 1460 + of_era / 36524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    let (year, month) = match month {
        0..10 => (year + era * 400, month + 3),
        _ => (year + era * 400 + 1, month - 9),
    };
    let (hour, minute, second) = (time / 3600, time / 60 % 60, time % 60);
    format!(
        "<{call}Response><{call}Result><Credentials>\
         <AccessKeyId>ASIAEXAMPLE</AccessKeyId><SecretAccessKey>HIDDEN-k</SecretAccessKey>\
         <SessionToken>HIDDEN-t</SessionToken>\
         <Expiration>{year}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z</Expiration>\
         </Credentials></{call}Result></{call}Response>"
    )
}

/// The form that the page sends to AWS.
pub fn login_form(roles: Option<&[LoginRole]>) -> String {
    let xml = match roles {
        None => "<Response><EncryptedAssertion>HIDDEN</EncryptedAssertion></Response>".into(),
        Some(roles) => {
            let value = |r: &LoginRole| {
                let LoginRole {
                    role_arn,
                    provider_arn,
                } = r;
                format!("<AttributeValue>{role_arn},{provider_arn}</AttributeValue>")
            };
            let values: String = roles.iter().map(value).collect();
            format!(
                "<Response><Subject>HIDDEN</Subject>\
                 <Attribute Name=\"https://aws.amazon.com/SAML/Attributes/Role\">{values}</Attribute></Response>"
            )
        }
    };
    let text = base64(xml.as_bytes())
        .replace('+', "%2B")
        .replace('=', "%3D");
    format!("SAMLResponse={text}")
}

fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::new();
    for part in bytes.chunks(3) {
        let bits = (0..3).fold(0, |n, i| {
            n << 8 | part.get(i).copied().unwrap_or(0) as usize
        });
        for i in 0..4 {
            let digit = DIGITS[bits >> (18 - 6 * i) & 63] as char;
            text.push(if i <= part.len() { digit } else { '=' });
        }
    }
    text
}

/// Counts while it lives.
struct Count(Arc<Mutex<Page>>, fn(&mut Page) -> &mut usize);

impl Count {
    fn new(page: &Arc<Mutex<Page>>, what: fn(&mut Page) -> &mut usize) -> Self {
        *what(&mut page.lock().unwrap()) += 1;
        Self(page.clone(), what)
    }
}

impl Drop for Count {
    fn drop(&mut self) {
        *(self.1)(&mut self.0.lock().unwrap()) -= 1;
    }
}

impl Browser for Company {
    fn open(&self, url: &str, _: &Path) -> Work<Closed> {
        assert!(url.starts_with("https://"));
        let page = self.0.clone();
        Box::pin(async move {
            let turn = page.lock().unwrap().turn.clone();
            let _turn = turn.lock().await;
            let closed = {
                let mut page = page.lock().unwrap();
                if !page.browser {
                    return Err(Error::NoBrowser);
                }
                page.windows += 1;
                page.closed.clone()
            };
            let _open = Count::new(&page, |p| &mut p.open);
            closed.notified().await;
            let page = page.lock().unwrap();
            Ok(page.why)
        })
    }

    fn show(&self, _: &str, _: &Path) {
        self.page().shown += 1;
    }

    fn response(&self, _: &str, _: &Path, time: Duration) -> Work<LoginResponse> {
        let page = self.0.clone();
        Box::pin(async move {
            let turn = page.lock().unwrap().turn.clone();
            let _turn = turn.lock().await;
            page.lock().unwrap().silent += 1;
            let _running = Count::new(&page, |p| &mut p.running);
            tokio::time::sleep(Duration::from_secs(1)).await;
            let form = {
                let page = page.lock().unwrap();
                match (page.browser, page.logged_in) {
                    (false, _) => return Err(Error::NoBrowser),
                    (true, true) => Some(login_form(page.roles.as_deref())),
                    (true, false) => None,
                }
            };
            let Some(form) = form else {
                tokio::time::sleep(time).await;
                return Err(Error::LoginNotFinished);
            };
            Ok(LoginResponse::from_form(&form)?)
        })
    }

    fn forget(&self, folder: &Path) -> Work<()> {
        let (page, folder) = (self.0.clone(), folder.to_owned());
        Box::pin(async move {
            let turn = page.lock().unwrap().turn.clone();
            let _turn = turn.lock().await;
            let mut page = page.lock().unwrap();
            if !page.deletes {
                let kind = std::io::ErrorKind::PermissionDenied;
                return Err(paguri_core::Error::NotWritable { path: folder, kind }.into());
            }
            page.forgotten += 1;
            page.logged_in = false;
            Ok(())
        })
    }
}

/// Of the person, in the credentials file that `with_active_session` uses.
pub const ORIGINAL: &str = "# mine\n[q]\na = b";

/// A service on its own thread and by the clock of the system, with one session that is active.
/// Its files are in `folder`.
pub fn with_active_session(folder: &Path) -> (Service, mpsc::UnboundedReceiver<Event>) {
    let paths = Paths::new(None, None, folder);
    std::fs::create_dir(folder.join(".aws")).unwrap();
    std::fs::write(&paths.credentials, ORIGINAL).unwrap();
    let mut store = Store::open(folder.join("paguri")).unwrap();
    let mut session = None;
    let added = store.change(|w| {
        let profile = ProfileName::new("p")?;
        w.add_profile(profile.clone())?;
        let kind = SessionKind::IamUser { mfa_device: None };
        session = Some(w.add_session("Example".into(), kind, profile, "eu-west-1".into())?);
        // So that the service has something to read from the keychain.
        let start_url = "https://example.awsapps.com/start";
        w.add_integration("Example Corp".into(), start_url, "eu-west-1".into())
            .map(drop)
    });
    added.unwrap();
    drop(store);
    let service = Service::start(Config {
        folder: folder.join("paguri"),
        paths,
        program: std::env::current_exe().unwrap(),
        source: Arc::new(|_, _| {
            Box::pin(async {
                let ends_at = SystemTime::now() + Duration::from_secs(HOUR);
                Ok(Keys::new("ASIA1".into(), "s".into(), "t".into(), ends_at).unwrap())
            })
        }),
        sso: Sso::new(Stuck, |region| {
            Client::stand_in(region, |_| async { Answer::NoConnection })
        }),
        saml: saml(),
        iam: iam(),
        updates: None,
        now: Arc::new(SystemTime::now),
    });
    let service = service.unwrap();
    let mut events = service.commands().listen();
    service.commands().send(Command::Start {
        session: session.unwrap(),
        agreement: None,
    });
    loop {
        if let Event::Changed(snapshot) = events.blocking_recv().unwrap()
            && snapshot.sessions[0].1 == State::Active
        {
            return (service, events);
        }
    }
}

/// A keychain that asks the person, who does not answer.
struct Stuck;

impl Keychain for Stuck {
    fn read(&self, _: &str) -> Result<Option<SecretString>, Error> {
        loop {
            std::thread::park();
        }
    }

    fn write(&self, _: &str, _: &SecretString) -> Result<(), Error> {
        Ok(())
    }

    fn delete(&self, _: &str) -> Result<(), Error> {
        Ok(())
    }
}
