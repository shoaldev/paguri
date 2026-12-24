//! Keys of an IAM User and of a role, against a stand-in for AWS.

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use paguri_aws::stand_in::{Answer, Request};
use paguri_aws::{Client, Error, MfaCode, Result};
use paguri_core::keys::{AccessKeys, Keys};

const ID: &str = "AKIAHIDDENEXAMPLE";
const DEVICE: &str = "arn:aws:iam::111122223333:mfa/ada";
const ROLE: &str = "arn:aws:iam::444455556666:role/Audit";

#[derive(Clone, Copy, PartialEq)]
enum Call {
    User,
    UserWithCode,
    Role,
}

async fn ask(
    call: Call,
    answer: impl Fn() -> Answer + Send + Sync + 'static,
) -> (Result<Keys>, Vec<Request>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let requests = asked.clone();
    let client = Client::stand_in("ap-southeast-1", move |request| {
        requests.lock().unwrap().push(request);
        let answer = answer();
        async { answer }
    });
    let keys = AccessKeys::new(ID, "HIDDEN-s").unwrap();
    let code = "123456".into();
    let mfa = (call == Call::UserWithCode).then_some(MfaCode {
        device: DEVICE,
        code: &code,
    });
    let result = match call {
        Call::User | Call::UserWithCode => client.keys_of_user(&keys, mfa).await,
        Call::Role => {
            let end = SystemTime::now() + Duration::from_secs(3600);
            let keys = Keys::new("ASIAHIDDEN".into(), "s".into(), "HIDDEN-t".into(), end);
            client
                .keys_of_role(&keys.unwrap(), ROLE, "paguri-ada")
                .await
        }
    };
    let asked = asked.lock().unwrap().clone();
    (result, asked)
}

fn keys(call: Call, end: &str) -> String {
    let name = match call {
        Call::Role => "AssumeRole",
        Call::User | Call::UserWithCode => "GetSessionToken",
    };
    format!(
        "<{name}Response><{name}Result><Credentials>\
         <AccessKeyId>ASIAEXAMPLE</AccessKeyId><SecretAccessKey>HIDDEN-k</SecretAccessKey>\
         <SessionToken>HIDDEN-t</SessionToken><Expiration>{end}</Expiration>\
         </Credentials></{name}Result></{name}Response>"
    )
}

#[tokio::test]
async fn each_call_is_signed_with_the_keys_it_was_given() {
    let role = "RoleArn=arn%3Aaws%3Aiam%3A%3A444455556666%3Arole%2FAudit";
    let device = "SerialNumber=arn%3Aaws%3Aiam%3A%3A111122223333%3Amfa%2Fada";
    for (call, signed_by, parts, not) in [
        (
            Call::User,
            ID,
            vec!["Action=GetSessionToken", "DurationSeconds=43200"],
            "SerialNumber",
        ),
        (
            Call::UserWithCode,
            ID,
            vec![device, "TokenCode=123456", "DurationSeconds=43200"],
            "Role",
        ),
        (
            Call::Role,
            "ASIAHIDDEN",
            vec![
                "Action=AssumeRole&",
                role,
                "RoleSessionName=paguri-ada",
                "DurationSeconds=3600",
            ],
            "TokenCode",
        ),
    ] {
        let (result, asked) =
            ask(call, move || Answer::Ok(keys(call, "2100-01-01T00:00:00Z"))).await;
        let expected = SystemTime::UNIX_EPOCH + Duration::from_secs(4_102_444_800);
        assert_eq!(result.unwrap().ends_at(), expected, "what AWS says");
        let [request] = &asked[..] else {
            panic!("{asked:?}")
        };
        let host = "https://sts.ap-southeast-1.amazonaws.com";
        assert!(request.url.starts_with(host));
        assert!(request.user_agent.contains("Paguri"));
        assert_eq!(request.signed_by.as_deref(), Some(signed_by));
        for part in parts {
            assert!(request.body.contains(part), "{part}: {}", request.body);
        }
        assert!(!request.body.contains(not), "{}", request.body);
        assert!(!request.body.contains("HIDDEN"));
    }
}

#[tokio::test(start_paused = true)]
async fn every_refusal_has_its_error() {
    use Call::{Role, User, UserWithCode};
    for (call, status, code, expected) in [
        (UserWithCode, 403, "AccessDenied", Error::WrongCode),
        (User, 403, "AccessDenied", Error::AccessDenied),
        (Role, 403, "AccessDenied", Error::RoleRefused),
        (User, 403, "InvalidClientTokenId", Error::KeysRefused),
        (
            UserWithCode,
            403,
            "SignatureDoesNotMatch",
            Error::KeysRefused,
        ),
        (User, 403, "RegionDisabledException", Error::RegionOff),
        (Role, 403, "RegionDisabledException", Error::RegionOff),
        (User, 503, "ServiceUnavailable", Error::SlowedDown),
        (Role, 400, "Odd", Error::Unexpected("Odd".into())),
    ] {
        let body = format!(
            "<ErrorResponse><Error><Type>Sender</Type><Code>{code}</Code>\
             <Message>HIDDEN {ID} 123456</Message></Error></ErrorResponse>"
        );
        let (result, _) = ask(call, move || Answer::Error(status, code, body.clone())).await;
        let error = result.unwrap_err();
        assert_eq!(error, expected, "{code}");
        let said = format!("{error} {error:?}");
        assert!(!said.contains("HIDDEN") && !said.contains("123456"));
    }
    let expired = "<ErrorResponse><Error><Code>ExpiredToken</Code></Error></ErrorResponse>";
    let (result, _) = ask(Role, move || {
        Answer::Error(403, "ExpiredToken", expired.into())
    })
    .await;
    assert!(matches!(result.unwrap_err(), Error::WrongInput(_)));
    let (result, _) = ask(User, || Answer::NoConnection).await;
    assert_eq!(result.unwrap_err(), Error::NoNetwork);
}

#[tokio::test]
async fn keys_that_cannot_be_used_are_no_keys() {
    for call in [Call::User, Call::Role] {
        let (ended, _) = ask(call, move || Answer::Ok(keys(call, "2001-01-01T00:00:00Z"))).await;
        assert!(matches!(ended.unwrap_err(), Error::WrongInput(_)));
    }
}
