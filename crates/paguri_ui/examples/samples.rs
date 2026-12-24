//! For developers: the window with made-up sessions and a made-up AWS (004 to 006,
//! quickstart.md). Everything it writes, also its AWS files, is in `target/paguri-samples`. Cargo never puts an example into the program.

use std::collections::{BTreeSet, HashMap};
use std::error::Error;
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use paguri_aws::Client;
use paguri_aws::stand_in::{Answer, Request};
use paguri_core::aws_files::Paths;
use paguri_core::keys::Keys;
use paguri_core::profile::ProfileName;
use paguri_core::session::SessionKind;
use paguri_core::workspace::{Store, Workspace};
use paguri_service::keychain::Keychain;
use paguri_service::sso::Sso;
use paguri_service::{Config, KeysFuture, Service};
use secrecy::SecretString;
use serde_json::json;

const USAGE: &str = "samples [how many, else the ten of the design]";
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
const HOUR: Duration = Duration::from_secs(3600);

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
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/paguri-samples");
    // `window.json` stays, to try whether the window comes back where it was.
    for old in ["workspace.json", ".aws/credentials", ".aws/config"] {
        let _ = fs::remove_file(folder.join(old));
    }
    fs::create_dir_all(folder.join(".aws"))?;
    fs::write(folder.join(".aws/credentials"), SOMEBODY_ELSES)?;
    Store::open(&folder)?.change(|workspace| fill(workspace, count))?;
    let sso = Sso::new(Memory::default(), |region| {
        let started = Arc::new(Mutex::new(SystemTime::now()));
        Client::stand_in(region, move |request| {
            let answer = answer(&request, &mut started.lock().unwrap());
            async { answer }
        })
    });
    let role_keys = sso.source();
    let service = Service::start(Config {
        paths: Paths::new(None, None, &folder),
        folder: folder.clone(),
        source: Arc::new(move |workspace, session| match session.kind {
            SessionKind::SingleSignOn { .. } => role_keys(workspace, session),
            _ => made_up_keys(),
        }),
        sso,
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
    for profile in ["shop-prod", "billing-audit", "ci", "data-lake"] {
        workspace.add_profile(ProfileName::new(profile)?)?;
    }
    for n in 0..count {
        let (alias, role, profile, region) = SAMPLES[n % SAMPLES.len()];
        let kind = match alias {
            "Billing Audit" => SessionKind::IamRoleChained,
            "CI User" => SessionKind::IamUser,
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
    Ok(())
}

fn made_up_keys() -> KeysFuture {
    Box::pin(async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let ends_at = SystemTime::now() + HOUR;
        let made_up = |name: &str| format!("made-up-{name}").into();
        Ok(Keys::new(
            made_up("key"),
            made_up("secret"),
            made_up("token"),
            ends_at,
        )?)
    })
}

/// A keychain that is gone when the program ends.
#[derive(Default)]
struct Memory(Mutex<HashMap<String, SecretString>>);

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

/// Plays AWS. `started` is when the login began; it is allowed after some seconds.
fn answer(request: &Request, started: &mut SystemTime) -> Answer {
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
        () if has("/token") => json!({"accessToken": "made-up", "expiresIn": 8 * 3600}),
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
            let ends_at = (now + HOUR).duration_since(UNIX_EPOCH).unwrap();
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
