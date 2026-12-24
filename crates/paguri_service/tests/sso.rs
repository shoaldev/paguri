//! The user stories of 003, with a stand-in for AWS and a keychain in memory.

mod common;

use std::time::{Duration, SystemTime};

use paguri_aws::Error as AwsError;
use paguri_core::integration::Integration;
use paguri_core::workspace::Workspace;
use paguri_service::keychain::Keychain;
use paguri_service::sso::{Login, Sso};
use paguri_service::{Error, Kind};

use common::{ACCOUNT, Aws, HOUR, REFRESH, ROLE};

fn integration() -> Integration {
    portal("https://example.awsapps.com/start")
}

fn portal(url: &str) -> Integration {
    let mut workspace = Workspace::default();
    let added = workspace.add_integration("Example Corp".into(), url, "eu-west-1".into());
    let id = added.unwrap();
    workspace.integration(id).unwrap().clone()
}

async fn sign_in(sso: &Sso) -> Result<Login, Error> {
    let integration = integration();
    let signed_in = sso.sign_in(&integration.start_url, &integration.region, |_| {});
    sso.keep(&integration, &signed_in.await?).await
}

fn not_signed_in<T: std::fmt::Debug>(result: Result<T, Error>) {
    assert_eq!(result.unwrap_err(), AwsError::NotSignedIn.into());
}

#[tokio::test]
async fn a_restart_needs_no_browser() {
    let aws = Aws::new(HOUR, false);
    not_signed_in(aws.sso().roles(&integration()).await);
    sign_in(&aws.sso()).await.unwrap();
    aws.sso().keys(&integration(), ACCOUNT, ROLE).await.unwrap();
    assert_eq!(aws.asked_for("/device_authorization"), 1);
    assert_eq!(aws.asked_for(REFRESH), 0);
}

#[tokio::test]
async fn a_sign_in_is_extended_once_for_all_who_wait() {
    let aws = Aws::new(60, true);
    assert!(sign_in(&aws.sso()).await.unwrap().extends);
    let sso = aws.sso();
    let integration = integration();
    let keys = || sso.keys(&integration, ACCOUNT, ROLE);
    let (a, b, c) = tokio::join!(keys(), keys(), keys());
    assert!(a.is_ok() && b.is_ok() && c.is_ok());
    assert_eq!(aws.asked_for(REFRESH), 1);
    // And the new one is kept.
    aws.sso().keys(&integration, ACCOUNT, ROLE).await.unwrap();
    assert_eq!(aws.asked_for(REFRESH), 1);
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
    aws.keychain.lock();
    let result = sign_in(&aws.sso()).await;
    assert_eq!(result, Err(Error::KeychainUnavailable));
    assert!(aws.asked.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_login_is_known_without_a_request() {
    let aws = Aws::new(HOUR, true);
    assert_eq!(aws.sso().login(&integration()).await, Ok(None));
    let kept = sign_in(&aws.sso()).await.unwrap();
    aws.change(|a| a.online = false);
    let found = aws.sso().login(&integration()).await.unwrap().unwrap();
    assert!(found.extends);
    // The keychain has whole seconds.
    let difference = kept.ends_at.duration_since(found.ends_at).unwrap();
    assert!(difference < Duration::from_secs(1));
    assert!(found.ends_at > SystemTime::now() + Duration::from_secs(HOUR - 60));
}

#[tokio::test]
async fn a_refusal_to_extend_is_final_and_a_missing_network_is_not() {
    let aws = Aws::new(60, true);
    sign_in(&aws.sso()).await.unwrap();
    aws.change(|a| a.online = false);
    let extend = || async { aws.sso().extend(&integration()).await.unwrap().extends };
    assert!(extend().await, "it may work later");
    aws.change(|a| (a.online, a.extends) = (true, false));
    assert!(!extend().await);
    let asked = aws.asked_for(REFRESH);
    aws.change(|a| a.extends = true);
    assert!(!extend().await);
    assert_eq!(aws.asked_for(REFRESH), asked, "not asked again");

    // The same after its end.
    let aws = Aws::new(0, true);
    sign_in(&aws.sso()).await.unwrap();
    aws.change(|a| a.extends = false);
    not_signed_in(aws.sso().extend(&integration()).await);
    let login = aws.sso().login(&integration()).await.unwrap().unwrap();
    assert!(!login.extends);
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
