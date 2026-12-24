//! A stand-in for AWS and a keychain in memory.

// Not every test uses all of it.
#![allow(dead_code)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use paguri_aws::Client;
use paguri_aws::stand_in::{Answer, Request};
use paguri_service::Error;
use paguri_service::keychain::Keychain;
use paguri_service::sso::Sso;
use secrecy::{ExposeSecret, SecretString};
use serde_json::json;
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
