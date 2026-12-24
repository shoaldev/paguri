//! Keys for the login on the page of a company, against a stand-in for AWS.

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use paguri_aws::stand_in::{Answer, Request};
use paguri_aws::{Client, Error, LoginResponse, Result};
use paguri_core::keys::Keys;
use paguri_core::session::LoginRole;

/// `<Response>HIDDEN</Response>`
const FORM: &str = "SAMLResponse=PFJlc3BvbnNlPkhJRERFTjwvUmVzcG9uc2U%2B";

fn role() -> LoginRole {
    LoginRole {
        role_arn: "arn:aws:iam::111122223333:role/Developer".into(),
        provider_arn: "arn:aws:iam::111122223333:saml-provider/Example".into(),
    }
}

async fn ask(answer: impl Fn() -> Answer + Send + Sync + 'static) -> (Result<Keys>, Vec<Request>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let requests = asked.clone();
    let client = Client::stand_in("ap-southeast-1", move |request| {
        requests.lock().unwrap().push(request);
        let answer = answer();
        async { answer }
    });
    let response = LoginResponse::from_form(FORM).unwrap();
    let keys = client.keys_with_saml(&role(), response).await;
    let asked = asked.lock().unwrap().clone();
    (keys, asked)
}

fn keys(end: &str) -> String {
    format!(
        "<AssumeRoleWithSAMLResponse><AssumeRoleWithSAMLResult><Credentials>\
         <AccessKeyId>ASIAEXAMPLE</AccessKeyId><SecretAccessKey>HIDDEN-k</SecretAccessKey>\
         <SessionToken>HIDDEN-t</SessionToken><Expiration>{end}</Expiration>\
         </Credentials></AssumeRoleWithSAMLResult></AssumeRoleWithSAMLResponse>"
    )
}

#[tokio::test]
async fn asks_for_an_hour_in_the_region_of_the_session() {
    let (result, asked) = ask(|| Answer::Ok(keys("2100-01-01T00:00:00Z"))).await;
    let ends_at = result.unwrap().ends_at();
    let expected = SystemTime::UNIX_EPOCH + Duration::from_secs(4_102_444_800);
    assert_eq!(ends_at, expected, "the end is what AWS says");
    let [request] = &asked[..] else {
        panic!("{asked:?}")
    };
    assert!(
        request
            .url
            .starts_with("https://sts.ap-southeast-1.amazonaws.com")
    );
    assert!(request.user_agent.contains("Paguri"));
    for part in [
        "Action=AssumeRoleWithSAML",
        "RoleArn=arn%3Aaws%3Aiam%3A%3A111122223333%3Arole%2FDeveloper",
        "PrincipalArn=arn%3Aaws%3Aiam%3A%3A111122223333%3Asaml-provider%2FExample",
        "SAMLAssertion=PFJlc3BvbnNlPkhJRERFTjwvUmVzcG9uc2U%2B",
        "DurationSeconds=3600",
    ] {
        assert!(request.body.contains(part), "{part}");
    }
}

#[tokio::test(start_paused = true)]
async fn every_refusal_has_its_error() {
    for (status, code, expected) in [
        (403, "IDPRejectedClaim", Error::LoginRefused),
        (400, "InvalidIdentityToken", Error::LoginRefused),
        (403, "AccessDenied", Error::LoginRefused),
        (400, "ExpiredTokenException", Error::LoginTooOld),
        (403, "RegionDisabledException", Error::RegionOff),
        (
            400,
            "PackedPolicyTooLarge",
            Error::Unexpected("PackedPolicyTooLarge".into()),
        ),
        (503, "ServiceUnavailable", Error::SlowedDown),
    ] {
        let body = format!(
            "<ErrorResponse><Error><Type>Sender</Type><Code>{code}</Code>\
             <Message>HIDDEN</Message></Error></ErrorResponse>"
        );
        let (result, _) = ask(move || Answer::Error(status, code, body.clone())).await;
        let error = result.unwrap_err();
        assert_eq!(error, expected);
        assert!(!format!("{error} {error:?}").contains("HIDDEN"));
    }
    let (result, _) = ask(|| Answer::NoConnection).await;
    assert_eq!(result.unwrap_err(), Error::NoNetwork);
}

#[tokio::test]
async fn keys_that_cannot_be_used_are_no_keys() {
    let (ended, _) = ask(|| Answer::Ok(keys("2001-01-01T00:00:00Z"))).await;
    assert!(matches!(ended.unwrap_err(), Error::WrongInput(_)));
    let (none, _) = ask(|| Answer::Ok("<AssumeRoleWithSAMLResponse/>".into())).await;
    assert!(matches!(none.unwrap_err(), Error::Unexpected(_)));
}

#[tokio::test(start_paused = true)]
async fn is_reachable_whatever_it_answers() {
    let client = |answer: fn() -> Answer| {
        Client::stand_in("ap-southeast-1", move |request| {
            assert!(request.url.contains("sts.ap-southeast-1."));
            assert!(!request.body.contains("SAMLAssertion"), "{request:?}");
            async move { answer() }
        })
    };
    let refused = client(|| Answer::Error(400, "ValidationError", "HIDDEN".into()));
    assert!(refused.reachable().await);
    let busy = client(|| Answer::Error(503, "ServiceUnavailable", String::new()));
    assert!(busy.reachable().await);
    assert!(!client(|| Answer::NoConnection).reachable().await);

    let silent = Client::stand_in("ap-southeast-1", |_| std::future::pending());
    let before = tokio::time::Instant::now();
    assert!(!silent.reachable().await);
    assert!(before.elapsed() <= Duration::from_secs(6));
}
