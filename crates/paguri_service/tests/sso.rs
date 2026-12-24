//! The user stories of 003, with a stand-in for AWS and a keychain in memory.

use std::collections::HashMap;
use std::fs;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use paguri_aws::stand_in::{Answer, Request};
use paguri_aws::{Client, Error as AwsError};
use paguri_core::aws_files::Paths;
use paguri_core::integration::Integration;
use paguri_core::profile::ProfileName;
use paguri_core::session::{SessionKind, State};
use paguri_core::workspace::Workspace;
use paguri_service::keychain::Keychain;
use paguri_service::sso::Sso;
use paguri_service::{Command, Commands, Config, Error, Event, Kind, Snapshot, prepare};
use secrecy::{ExposeSecret, SecretString};
use serde_json::json;
use tokio::sync::mpsc;

const ACCOUNT: &str = "111122223333";
const ROLE: &str = "ReadOnlyAccess";
const HOUR: u64 = 3600;

/// What outlives a restart: the keychain. None: it is locked.
#[derive(Clone)]
struct Memory(Arc<Mutex<Option<HashMap<String, String>>>>);

impl Memory {
    fn with<T>(&self, work: impl FnOnce(&mut HashMap<String, String>) -> T) -> Result<T, Error> {
        let mut entries = self.0.lock().unwrap();
        entries.as_mut().map(work).ok_or(Error::KeychainUnavailable)
    }

    fn len(&self) -> usize {
        self.with(|e| e.len()).unwrap()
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

/// AWS as one test wants it.
#[derive(Clone, Copy)]
struct Behavior {
    /// How long a token lives.
    life: u64,
    extends: bool,
    online: bool,
}

struct Aws {
    keychain: Memory,
    behavior: Arc<Mutex<Behavior>>,
    asked: Arc<Mutex<Vec<Request>>>,
}

impl Aws {
    fn new(life: u64, extends: bool) -> Self {
        let behavior = Behavior {
            life,
            extends,
            online: true,
        };
        Self {
            keychain: Memory(Arc::new(Mutex::new(Some(HashMap::new())))),
            behavior: Arc::new(Mutex::new(behavior)),
            asked: Arc::default(),
        }
    }

    /// The app after a start.
    fn sso(&self) -> Sso {
        let (behavior, asked) = (self.behavior.clone(), self.asked.clone());
        Sso::new(self.keychain.clone(), move |region| {
            let (behavior, asked) = (behavior.clone(), asked.clone());
            Client::stand_in(region, move |request| {
                let answer = answer(*behavior.lock().unwrap(), &request);
                asked.lock().unwrap().push(request);
                async { answer }
            })
        })
    }

    fn change(&self, change: impl FnOnce(&mut Behavior)) {
        change(&mut self.behavior.lock().unwrap());
    }

    fn asked_for(&self, what: &str) -> usize {
        let asked = self.asked.lock().unwrap();
        let of_kind = asked.iter();
        of_kind
            .filter(|r| r.url.contains(what) || r.body.contains(what))
            .count()
    }
}

fn answer(aws: Behavior, request: &Request) -> Answer {
    let has = |what| request.url.contains(what);
    let in_an_hour = SystemTime::now() + Duration::from_secs(HOUR);
    let in_an_hour = in_an_hour.duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
    let extending = request.body.contains(r#""grantType":"refresh_token""#);
    let body = match () {
        () if !aws.online => return Answer::NoConnection,
        () if has("/client/register") => json!({"clientId": "id", "clientSecret": "HIDDEN-c"}),
        () if has("/device_authorization") => json!({
            "deviceCode": "HIDDEN-d", "userCode": "KQWX-PLMD", "interval": 1, "expiresIn": 600,
            "verificationUriComplete": "https://example.awsapps.com/start/#/device",
        }),
        () if extending && !aws.extends => {
            let text = "HIDDEN".to_owned();
            return Answer::Error(400, "InvalidGrantException", text);
        }
        () if has("/token") => json!({
            "accessToken": "HIDDEN-a", "expiresIn": if extending { HOUR } else { aws.life },
            "refreshToken": aws.extends.then_some("HIDDEN-r"),
        }),
        () if has("/assignment/accounts") => json!({"accountList": [
            {"accountId": ACCOUNT, "accountName": "Shop Production"},
        ]}),
        () if has("/assignment/roles") => json!({"roleList": [{"roleName": ROLE}]}),
        () if has("/federation/credentials") => json!({"roleCredentials": {
            "accessKeyId": "ASIAEXAMPLE", "secretAccessKey": "HIDDEN-k",
            "sessionToken": "HIDDEN-t", "expiration": in_an_hour,
        }}),
        () if has("/logout") => json!({}),
        () => panic!("{request:?}"),
    };
    Answer::Ok(body.to_string())
}

fn integration() -> Integration {
    portal("https://example.awsapps.com/start")
}

fn portal(url: &str) -> Integration {
    let mut workspace = Workspace::default();
    let added = workspace.add_integration("Example Corp".into(), url, "eu-west-1".into());
    let id = added.unwrap();
    workspace.integration(id).unwrap().clone()
}

async fn sign_in(sso: &Sso) -> Result<bool, Error> {
    sso.sign_in(&integration(), |_| {}).await
}

fn not_signed_in<T: std::fmt::Debug>(result: Result<T, Error>) {
    assert_eq!(result.unwrap_err(), AwsError::NotSignedIn.into());
}

async fn changed(
    events: &mut mpsc::UnboundedReceiver<Event>,
    until: impl Fn(&Snapshot) -> bool,
) -> (Snapshot, String) {
    let mut said = String::new();
    loop {
        let event = events.recv().await.unwrap();
        said += &format!("{event:?}\n");
        match event {
            Event::Changed(snapshot) if until(&snapshot) => return (snapshot, said),
            Event::Changed(_) => {}
            other => panic!("{other:?}"),
        }
    }
}

fn add_integration(commands: &Commands) {
    commands.send(Command::AddIntegration {
        alias: "Example Corp".into(),
        start_url: "https://example.awsapps.com/start/#/".into(),
        region: "eu-west-1".into(),
    });
}

#[tokio::test]
async fn from_the_code_to_the_credentials_file() {
    let aws = Aws::new(HOUR, false);
    let sso = aws.sso();
    let folder = tempfile::tempdir().unwrap();
    let paths = Paths::new(None, None, folder.path());
    let config = Config {
        folder: folder.path().join("paguri"),
        paths: paths.clone(),
        source: sso.source(),
        now: Arc::new(SystemTime::now),
    };
    let (commands, runner) = prepare(config).unwrap();
    let runner = tokio::spawn(runner.run());
    let mut events = commands.listen();
    add_integration(&commands);
    let (snapshot, _) = changed(&mut events, |s| !s.integrations.is_empty()).await;
    let integration = &snapshot.integrations[0];

    let mut code = None;
    let extendable = sso.sign_in(integration, |c| code = Some(c)).await;
    assert_eq!(extendable, Ok(false));
    assert_eq!(code.unwrap().code, "KQWX-PLMD");
    let roles = sso.roles(integration).await.unwrap();
    assert_eq!(roles.len(), 1);
    assert_eq!(roles[0].account_name, "Shop Production");

    commands.send(Command::AddSession {
        alias: roles[0].account_name.clone(),
        kind: SessionKind::SingleSignOn {
            integration: integration.id(),
            account_id: roles[0].account_id.clone(),
            role: roles[0].role.clone(),
        },
        profile: ProfileName::default(),
        region: "eu-west-1".into(),
    });
    let (snapshot, _) = changed(&mut events, |s| !s.sessions.is_empty()).await;
    let session = snapshot.sessions[0].0.id();
    commands.send(Command::Start {
        session,
        agreement: None,
    });
    let (_, said) = changed(&mut events, |s| s.sessions[0].1 == State::Active).await;
    let written = fs::read_to_string(&paths.credentials).unwrap();
    assert!(written.contains("ASIAEXAMPLE"), "{written}");

    // The tokens are in the keychain and nowhere else.
    assert_eq!(aws.keychain.len(), 1);
    assert!(!said.contains("HIDDEN"), "{said}");
    let workspace = folder.path().join("paguri").join("workspace.json");
    let workspace = fs::read_to_string(workspace).unwrap();
    assert!(workspace.contains(ROLE));
    assert!(!workspace.contains("HIDDEN"), "{workspace}");
    commands.send(Command::ShutDown);
    runner.await.unwrap();
    assert!(!written.contains("HIDDEN-a"));
}

#[tokio::test]
async fn a_restart_needs_no_browser() {
    let aws = Aws::new(HOUR, false);
    not_signed_in(aws.sso().roles(&integration()).await);
    sign_in(&aws.sso()).await.unwrap();
    aws.sso().keys(&integration(), ACCOUNT, ROLE).await.unwrap();
    assert_eq!(aws.asked_for("/device_authorization"), 1);
    assert_eq!(aws.asked_for(r#""grantType":"refresh_token""#), 0);
}

#[tokio::test]
async fn a_sign_in_is_extended_once_for_all_who_wait() {
    let aws = Aws::new(60, true);
    assert_eq!(sign_in(&aws.sso()).await, Ok(true));
    let sso = aws.sso();
    let integration = integration();
    let keys = || sso.keys(&integration, ACCOUNT, ROLE);
    let (a, b, c) = tokio::join!(keys(), keys(), keys());
    assert!(a.is_ok() && b.is_ok() && c.is_ok());
    assert_eq!(aws.asked_for(r#""grantType":"refresh_token""#), 1);
    // And the new one is kept.
    aws.sso().keys(&integration, ACCOUNT, ROLE).await.unwrap();
    assert_eq!(aws.asked_for(r#""grantType":"refresh_token""#), 1);
}

#[tokio::test]
async fn a_sign_in_that_cannot_be_extended_is_used_until_its_end() {
    let aws = Aws::new(60, false);
    sign_in(&aws.sso()).await.unwrap();
    assert!(aws.sso().keys(&integration(), ACCOUNT, ROLE).await.is_ok());

    let aws = Aws::new(0, false);
    sign_in(&aws.sso()).await.unwrap();
    not_signed_in(aws.sso().keys(&integration(), ACCOUNT, ROLE).await);
}

#[tokio::test]
async fn an_ended_sign_in_may_still_be_extended_when_the_network_is_back() {
    let aws = Aws::new(0, true);
    sign_in(&aws.sso()).await.unwrap();
    aws.change(|a| a.online = false);
    let error = aws.sso().keys(&integration(), ACCOUNT, ROLE).await;
    assert_eq!(error.unwrap_err().kind(), Kind::NoNetwork);
    aws.change(|a| a.online = true);
    assert!(aws.sso().keys(&integration(), ACCOUNT, ROLE).await.is_ok());
}

#[tokio::test]
async fn a_token_does_not_go_to_another_portal() {
    let aws = Aws::new(HOUR, false);
    sign_in(&aws.sso()).await.unwrap();
    // The same number, as in a new workspace.
    let other = portal("https://other.awsapps.com/start");
    assert_eq!(other.id(), integration().id());
    not_signed_in(aws.sso().roles(&other).await);
}

#[tokio::test]
async fn signing_out_ends_it_at_aws_and_in_the_keychain() {
    let aws = Aws::new(HOUR, false);
    sign_in(&aws.sso()).await.unwrap();
    aws.sso().sign_out(&integration()).await.unwrap();
    assert_eq!(aws.asked_for("/logout"), 1);
    assert_eq!(aws.keychain.len(), 0);
    not_signed_in(aws.sso().roles(&integration()).await);
    // Once more does nothing.
    aws.sso().sign_out(&integration()).await.unwrap();
    assert_eq!(aws.asked_for("/logout"), 1);
}

#[tokio::test]
async fn signing_out_without_a_network_forgets_it_and_says_so() {
    for life in [HOUR, 0] {
        let aws = Aws::new(life, true);
        sign_in(&aws.sso()).await.unwrap();
        aws.change(|a| a.online = false);
        let error = aws.sso().sign_out(&integration()).await.unwrap_err();
        assert_eq!(error.kind(), Kind::NoNetwork);
        assert_eq!(aws.keychain.len(), 0);
    }
}

#[tokio::test]
async fn without_a_keychain_the_browser_does_not_open() {
    let aws = Aws::new(HOUR, false);
    *aws.keychain.0.lock().unwrap() = None;
    let (sso, integration) = (aws.sso(), integration());
    let result = sso.sign_in(&integration, |_| panic!("opened")).await;
    assert_eq!(result, Err(Error::KeychainUnavailable));
    assert!(aws.asked.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_value_somebody_changed_is_no_sign_in() {
    let aws = Aws::new(HOUR, false);
    let keychain = &aws.keychain;
    keychain.write("integration-1", &"not ours".into()).unwrap();
    not_signed_in(aws.sso().roles(&integration()).await);
}

#[test]
fn every_failure_has_its_kind_and_a_sentence() {
    let path = || "credentials".into();
    let denied = std::io::ErrorKind::PermissionDenied;
    use paguri_core::Error as Core;
    for (error, kind) in [
        (AwsError::NotSignedIn.into(), Kind::NotSignedIn),
        (AwsError::TimedOut.into(), Kind::NotSignedIn),
        (AwsError::AccessDenied.into(), Kind::AccessDenied),
        (AwsError::NoNetwork.into(), Kind::NoNetwork),
        (AwsError::SlowedDown.into(), Kind::SlowedDown),
        (AwsError::WrongInput("No").into(), Kind::WrongInput),
        (Core::WrongInput("No").into(), Kind::WrongInput),
        (Error::KeychainUnavailable, Kind::KeychainUnavailable),
        (
            Core::NotWritable {
                path: path(),
                kind: denied,
            }
            .into(),
            Kind::AwsFileNotWritable,
        ),
        (
            Core::InUse { path: path() }.into(),
            Kind::AwsFileNotWritable,
        ),
        (AwsError::Unexpected("X".into()).into(), Kind::Unexpected),
        (Error::KeysEnded, Kind::Unexpected),
    ] {
        let error: Error = error;
        assert_eq!(error.kind(), kind, "{error}");
        assert!(!error.to_string().is_empty());
    }
}
