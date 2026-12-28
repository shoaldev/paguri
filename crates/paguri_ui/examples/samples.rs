//! For developers: the window and the tray with made-up sessions and a made-up AWS (004 to 012,
//! quickstart.md). Everything it writes, also its AWS files, is in `target/paguri-samples`. Cargo never puts an example into the program.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use jiff::Timestamp;
use paguri_aws::stand_in::{Answer, Request};
use paguri_aws::{Client, LoginResponse};
use paguri_core::aws_files::Paths;
use paguri_core::list::{Filter, Provider};
use paguri_core::profile::ProfileName;
use paguri_core::session::{Access, Assumer, Draft, SessionKind};
use paguri_core::workspace::{Method, Store, Workspace};
use paguri_service::browser::{Browser, Closed, Work};
use paguri_service::iam::Iam;
use paguri_service::keychain::Keychain;
use paguri_service::saml::Saml;
use paguri_service::sso::Sso;
use paguri_service::{Config, Service, Updates};
use secrecy::SecretString;
use serde_json::json;

const USAGE: &str = "samples [how many, else the ten of the design] [offline | login-ends | process | \
                     moved | odd-path]";
/// With `offline`: when AWS Single Sign-On cannot be reached. The keys are renewed after a minute.
const OFFLINE: std::ops::Range<Duration> = Duration::from_secs(45)..Duration::from_secs(240);
const SHORT_KEYS: Duration = Duration::from_secs(11 * 60);
/// With `login-ends`.
const SHORT_LOGIN: Duration = Duration::from_secs(180);
/// AWS refuses this one.
const REFUSED: &str = "Data Platform";
/// A login, as if the person had allowed it in the browser.
const ALLOWED_AFTER: Duration = Duration::from_secs(5);
/// Not written by Paguri, so it asks before it replaces this.
const SOMEBODY_ELSES: &str = "\
[billing-audit]
aws_access_key_id = made-up-long-term-key
aws_secret_access_key = made-up-long-term-secret
";
/// The only code that is right. AWS takes it more than once here.
const CODE: &str = "123456";
/// No role may be assumed from the session of this name.
const NOT_TRUSTED: &str = "NotTrusted";
const HOUR: Duration = Duration::from_secs(3600);

/// What the page of the company sends: Developer and ReadOnly in 111122223333, Developer in
/// 444455556666.
const FORM: &str = "SAMLResponse=\
    PFJlc3BvbnNlPjxBdHRyaWJ1dGUgTmFtZT0iaHR0cHM6Ly9hd3MuYW1hem9uLmNvbS9TQU1ML0F0dHJpYnV0ZXMvUm\
    9sZSI%2BPEF0dHJpYnV0ZVZhbHVlPmFybjphd3M6aWFtOjoxMTExMjIyMjMzMzM6cm9sZS9EZXZlbG9wZXIsYXJuOm\
    F3czppYW06OjExMTEyMjIyMzMzMzpzYW1sLXByb3ZpZGVyL0V4YW1wbGU8L0F0dHJpYnV0ZVZhbHVlPjxBdHRyaWJ1\
    dGVWYWx1ZT5hcm46YXdzOmlhbTo6MTExMTIyMjIzMzMzOnJvbGUvUmVhZE9ubHksYXJuOmF3czppYW06OjExMTEyMj\
    IyMzMzMzpzYW1sLXByb3ZpZGVyL0V4YW1wbGU8L0F0dHJpYnV0ZVZhbHVlPjxBdHRyaWJ1dGVWYWx1ZT5hcm46YXdz\
    OmlhbTo6NDQ0NDU1NTU2NjY2OnJvbGUvRGV2ZWxvcGVyLGFybjphd3M6aWFtOjo0NDQ0NTU1NTY2NjY6c2FtbC1wcm\
    92aWRlci9FeGFtcGxlPC9BdHRyaWJ1dGVWYWx1ZT48L0F0dHJpYnV0ZT48L1Jlc3BvbnNlPg%3D%3D";
/// Alias, role, SAML 2.0 Url. The second login does not include its role.
const FEDERATED: [(&str, &str, &str); 2] = [
    (
        "Example Platform",
        "Developer",
        "https://login.example.com/saml/aws",
    ),
    (
        "Example Partner",
        "Admin",
        "https://sso.example.org/app/aws",
    ),
];

/// Alias, role, profile, region, as in `../paguri-design/exports/Main.png`.
const SAMPLES: [(&str, &str, &str, &str); 10] = [
    (
        "Shop Production",
        "ReadOnlyAccess",
        "shop-prod",
        "ap-southeast-1",
    ),
    (
        "Shop Staging",
        "PowerUserAccess",
        "default",
        "ap-southeast-1",
    ),
    (
        "Shop Production",
        "AdministratorAccess",
        "shop-prod",
        "ap-southeast-1",
    ),
    (
        "Shop Development",
        "AdministratorAccess",
        "default",
        "ap-southeast-1",
    ),
    ("Billing Audit", "", "billing-audit", "us-east-1"),
    ("CI User", "", "ci", "us-east-1"),
    (REFUSED, "DataEngineer", "data-lake", "us-west-2"),
    ("Log Archive", "ReadOnlyAccess", "default", "ap-southeast-1"),
    (
        "Network Hub",
        "NetworkAdministrator",
        "default",
        "ap-southeast-1",
    ),
    ("Security", "SecurityAudit", "default", "us-east-1"),
];

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let count = match args.next() {
        Some(count) => count.parse().map_err(|_| USAGE)?,
        None => SAMPLES.len(),
    };
    let mode = args.next();
    let (keys, login, offline) = match mode.as_deref() {
        None => (HOUR, 8 * HOUR, false),
        Some("offline") => (SHORT_KEYS, 8 * HOUR, true),
        Some("login-ends") => (HOUR, SHORT_LOGIN, false),
        Some("process" | "moved" | "odd-path") => (HOUR, 8 * HOUR, false),
        Some(_) => return Err(USAGE.into()),
    };
    let begin = Instant::now();
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/paguri-samples");
    // `window.json` stays, to try whether the window comes back where it was.
    for old in ["workspace.json", ".aws/credentials", ".aws/config"] {
        let _ = fs::remove_file(folder.join(old));
    }
    fs::create_dir_all(folder.join(".aws"))?;
    fs::write(folder.join(".aws/credentials"), SOMEBODY_ELSES)?;
    // With `credential-process-method`, but nothing here answers the tools.
    let odd = folder.join("a#b");
    let program = match mode.as_deref() {
        Some("moved") => folder.join("moved"),
        Some("odd-path") => {
            fs::write(&odd, "")?;
            odd
        }
        _ => std::env::current_exe()?,
    };
    let keychain = Memory::default();
    let mut store = Store::open(&folder)?;
    store.change(|workspace| fill(workspace, count))?;
    if matches!(mode.as_deref(), Some("process" | "moved" | "odd-path")) {
        store.change(|workspace| {
            workspace.set_method(Method::CredentialProcess);
            Ok(())
        })?;
    }
    let sessions = store.workspace().sessions().iter();
    for user in sessions.filter(|s| matches!(s.kind, SessionKind::IamUser { .. })) {
        let id = user.id().number();
        let made_up = json!({"access_key_id": "AKIAMADEUPEXAMPLE", "secret_access_key": "made-up"});
        keychain.write(&format!("session-{id}"), &made_up.to_string().into())?;
    }
    let iam = Iam::new(
        keychain.clone(),
        |region| Client::stand_in(region, iam_keys),
        "Ada",
    );
    let sso = Sso::new(keychain, move |region| {
        let started = Arc::new(Mutex::new(SystemTime::now()));
        Client::stand_in(region, move |request| {
            let answer = if offline && OFFLINE.contains(&begin.elapsed()) {
                Answer::NoConnection
            } else {
                answer(&request, &mut started.lock().unwrap(), keys, login)
            };
            async { answer }
        })
    });
    let saml = Saml::new(
        Pretend::default(),
        |region| Client::stand_in(region, saml_keys),
        &folder,
    );
    let service = Service::start(Config {
        paths: Paths::new(None, None, &folder),
        program,
        folder: folder.clone(),
        source: iam.source(saml.source(sso.source())),
        sso,
        saml,
        iam,
        updates: Updates::new(
            env!("CARGO_PKG_VERSION"),
            Client::stand_in("us-east-1", |_| async {
                Answer::Ok(r#"[{"tag_name": "v99.0.0"}]"#.into())
            }),
            &std::env::current_exe()?,
        ),
        now: Arc::new(SystemTime::now),
    });
    paguri_ui::run(service, folder);
    Ok(())
}

fn fill(workspace: &mut Workspace, count: usize) -> paguri_core::Result<()> {
    if count == 0 {
        return Ok(());
    }
    let start_url = "https://example.awsapps.com/start";
    let region = "ap-southeast-1".to_owned();
    let company = workspace.add_integration("Example Corp".into(), start_url, region.clone())?;
    workspace.add_integration("Example Labs".into(), start_url, region)?;
    for profile in ["shop-prod", "billing-audit", "ci", "data-lake", "example"] {
        workspace.add_profile(ProfileName::new(profile)?)?;
    }
    for n in 0..count {
        let (alias, role, profile, region) = SAMPLES[n % SAMPLES.len()];
        let kind = match alias {
            "Billing Audit" => SessionKind::IamRoleChained {
                assumer: Assumer::Role {
                    integration: company,
                    account_id: account_id("Shop Production"),
                    role: "ReadOnlyAccess".into(),
                },
                role_arn: "arn:aws:iam::444455556666:role/BillingAudit".into(),
                role_session_name: None,
            },
            "CI User" => SessionKind::IamUser {
                mfa_device: Some("arn:aws:iam::111122223333:mfa/ci".into()),
            },
            _ => SessionKind::SingleSignOn {
                integration: company,
                account_id: account_id(alias),
                role: role.into(),
            },
        };
        let alias = match n / SAMPLES.len() {
            0 => alias.to_owned(),
            round => format!("{alias} {}", round + 1),
        };
        workspace.add_session(alias, kind, ProfileName::new(profile)?, region.into())?;
    }
    for (alias, role, url) in FEDERATED {
        workspace.add_draft(draft(
            alias,
            Access::Federated {
                url: url.into(),
                role_arn: format!("arn:aws:iam::111122223333:role/{role}"),
                provider_arn: "arn:aws:iam::111122223333:saml-provider/Example".into(),
            },
        )?)?;
    }
    let plain = Access::User {
        mfa_device: String::new(),
    };
    workspace.add_draft(draft("Backup User", plain)?)?;
    let gone = Assumer::Role {
        integration: company,
        account_id: "444455556666".into(),
        role: "Removed".into(),
    };
    let assumer = |alias: &str| {
        let session = workspace.sessions().iter().find(|s| s.alias == alias);
        session.and_then(Assumer::of)
    };
    let chained = [
        ("Night Backup", assumer("CI User"), "Backup"),
        ("Partner Audit", assumer("Example Platform"), "Audit"),
        ("Closed Account", assumer("Backup User"), NOT_TRUSTED),
        ("Old Project", Some(gone), "Audit"),
    ];
    for (alias, assumer, role) in chained {
        // With a few samples only there may be no CI User.
        let Some(assumer) = assumer else {
            continue;
        };
        let access = Access::Chained {
            assumer,
            role_arn: format!("arn:aws:iam::444455556666:role/{role}"),
            role_session_name: String::new(),
        };
        workspace.add_draft(draft(alias, access)?)?;
    }
    let production = Filter {
        profiles: [ProfileName::new("shop-prod")?].into(),
        ..Filter::default()
    };
    workspace.save_segment("Production", production)?;
    let users = Filter {
        providers: [Provider::IamUser].into(),
        ..Filter::default()
    };
    workspace.save_segment("IAM Users", users)?;
    let logged_in = workspace.addresses()[0].id();
    workspace.note_login(logged_in, true)?;
    Ok(())
}

fn draft(alias: &str, access: Access) -> paguri_core::Result<Draft> {
    Ok(Draft {
        alias: alias.into(),
        profile: ProfileName::new("example")?,
        region: "ap-southeast-1".into(),
        access,
    })
}

/// A browser without a window. Whoever chooses Continue has logged in.
#[derive(Default)]
struct Pretend(Arc<Mutex<HashSet<PathBuf>>>);

impl Browser for Pretend {
    fn open(&self, _: &str, folder: &Path) -> Work<Closed> {
        self.0.lock().unwrap().insert(folder.into());
        Box::pin(async {
            tokio::time::sleep(ALLOWED_AFTER).await;
            Ok(Closed::LoggedIn)
        })
    }

    fn show(&self, _: &str, _: &Path) {}

    fn response(&self, url: &str, folder: &Path, _: Duration) -> Work<LoginResponse> {
        let logged_in = url == FEDERATED[0].2 || self.0.lock().unwrap().contains(folder);
        Box::pin(async move {
            tokio::time::sleep(Duration::from_secs(1)).await;
            if !logged_in {
                return Err(paguri_service::Error::LoginNotFinished);
            }
            Ok(LoginResponse::from_form(FORM)?)
        })
    }

    fn forget(&self, folder: &Path) -> Work<()> {
        self.0.lock().unwrap().remove(folder);
        Box::pin(async { Ok(()) })
    }
}

async fn saml_keys(_: Request) -> Answer {
    sts_keys("AssumeRoleWithSAML", HOUR)
}

async fn iam_keys(request: Request) -> Answer {
    tokio::time::sleep(Duration::from_secs(1)).await;
    let has = |what: &str| request.body.contains(what);
    if has(NOT_TRUSTED) || has("TokenCode=") && !has(&format!("TokenCode={CODE}")) {
        let body = "<ErrorResponse><Error><Code>AccessDenied</Code></Error></ErrorResponse>";
        return Answer::Error(403, "AccessDenied", body.into());
    }
    // The real page of AWS then says that the token is not valid.
    if has("Action=getSigninToken&") {
        return Answer::Ok(r#"{"SigninToken":"made-up"}"#.into());
    }
    if has("Action=GetSessionToken&") {
        return sts_keys("GetSessionToken", 12 * HOUR);
    }
    sts_keys("AssumeRole", HOUR)
}

fn sts_keys(call: &str, life: Duration) -> Answer {
    let ends_at = Timestamp::try_from(SystemTime::now() + life).unwrap();
    Answer::Ok(format!(
        "<{call}Response><{call}Result><Credentials>\
         <AccessKeyId>made-up-key</AccessKeyId><SecretAccessKey>made-up-secret</SecretAccessKey>\
         <SessionToken>made-up-token</SessionToken><Expiration>{ends_at}</Expiration>\
         </Credentials></{call}Result></{call}Response>"
    ))
}

/// A keychain that is gone when the program ends.
#[derive(Default, Clone)]
struct Memory(Arc<Mutex<HashMap<String, SecretString>>>);

impl Keychain for Memory {
    fn read(&self, name: &str) -> Result<Option<SecretString>, paguri_service::Error> {
        Ok(self.0.lock().unwrap().get(name).cloned())
    }

    fn write(&self, name: &str, value: &SecretString) -> Result<(), paguri_service::Error> {
        self.0.lock().unwrap().insert(name.into(), value.clone());
        Ok(())
    }

    fn delete(&self, name: &str) -> Result<(), paguri_service::Error> {
        self.0.lock().unwrap().remove(name);
        Ok(())
    }
}

/// Plays AWS. `started` is when the login began; it is allowed after some seconds. `keys` and
/// `login`: how long they last.
fn answer(request: &Request, started: &mut SystemTime, keys: Duration, login: Duration) -> Answer {
    let has = |what: &str| request.url.contains(what);
    let refuse = |name| Answer::Error(400, name, r#"{"message":"made up"}"#.into());
    let sso = || SAMPLES.iter().filter(|(_, role, ..)| !role.is_empty());
    let now = SystemTime::now();
    let body = match () {
        () if has("/client/register") => json!({"clientId": "id", "clientSecret": "made-up"}),
        () if has("/device_authorization") => {
            *started = now;
            json!({
                "deviceCode": "made-up", "userCode": "KQWX-PLMD", "interval": 1, "expiresIn": 600,
                "verificationUriComplete": "https://example.com",
            })
        }
        () if has("/token") && now < *started + ALLOWED_AFTER => {
            return refuse("AuthorizationPendingException");
        }
        () if has("/token") => json!({"accessToken": "made-up", "expiresIn": login.as_secs()}),
        () if has("/assignment/accounts") => {
            let accounts: BTreeSet<_> = sso().map(|(alias, ..)| *alias).collect();
            let account = |name| json!({"accountId": account_id(name), "accountName": name});
            json!({"accountList": accounts.into_iter().map(account).collect::<Vec<_>>()})
        }
        () if has("/assignment/roles") => {
            let roles = sso().filter(|(alias, ..)| has(&account_id(alias)));
            let roles: Vec<_> = roles
                .map(|(_, role, ..)| json!({"roleName": role}))
                .collect();
            json!({ "roleList": roles })
        }
        () if has("/federation/credentials") && has(&account_id(REFUSED)) => {
            return Answer::Error(403, "ForbiddenException", "{}".into());
        }
        () if has("/federation/credentials") => {
            let ends_at = (now + keys).duration_since(UNIX_EPOCH).unwrap();
            json!({"roleCredentials": {
                "accessKeyId": "made-up-key", "secretAccessKey": "made-up-secret",
                "sessionToken": "made-up-token", "expiration": ends_at.as_millis() as u64,
            }})
        }
        () => json!({}),
    };
    Answer::Ok(body.to_string())
}

/// Made up, one for each account.
fn account_id(alias: &str) -> String {
    let place = SAMPLES.iter().position(|(name, ..)| *name == alias);
    format!("1111222233{:02}", 33 + place.unwrap_or_default())
}
