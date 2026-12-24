//! For developers: the window with made-up sessions (004, quickstart.md). Everything it writes,
//! also its AWS files, is in `target/paguri-samples`. Cargo never puts an example into the program.

use std::error::Error;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use paguri_core::aws_files::Paths;
use paguri_core::keys::Keys;
use paguri_core::profile::ProfileName;
use paguri_core::session::{Session, SessionKind};
use paguri_core::workspace::{Store, Workspace};
use paguri_service::{Config, KeysFuture, Service};

const USAGE: &str = "samples [how many, else the ten of the design]";
/// AWS refuses this one.
const REFUSED: &str = "Data Platform";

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
    Store::open(&folder)?.change(|workspace| fill(workspace, count))?;
    let service = Service::start(Config {
        paths: Paths::new(None, None, &folder),
        folder: folder.clone(),
        source: Arc::new(|_, session| keys(session)),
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
                account_id: "111122223333".into(),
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

fn keys(session: Session) -> KeysFuture {
    Box::pin(async move {
        tokio::time::sleep(Duration::from_secs(1)).await;
        if session.alias == REFUSED {
            return Err(paguri_aws::Error::AccessDenied.into());
        }
        let ends_at = SystemTime::now() + Duration::from_secs(3600);
        let made_up = |name: &str| format!("made-up-{name}").into();
        Ok(Keys::new(
            made_up("key"),
            made_up("secret"),
            made_up("token"),
            ends_at,
        )?)
    })
}
