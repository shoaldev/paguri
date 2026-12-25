//! The address of the web console, against a stand-in for AWS.

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use paguri_aws::stand_in::{Answer, Request};
use paguri_aws::{Client, Error};
use paguri_core::keys::Keys;
use secrecy::{ExposeSecret as _, SecretString};

async fn ask(
    hours: Option<u8>,
    answer: impl Fn(&Request) -> Answer + Send + Sync + 'static,
) -> (Result<SecretString, Error>, Vec<Request>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let requests = asked.clone();
    let client = Client::stand_in("ap-southeast-1", move |request| {
        let answer = answer(&request);
        requests.lock().unwrap().push(request);
        async { answer }
    });
    let end = SystemTime::now() + Duration::from_secs(3600);
    let keys = Keys::new("ASIAHIDDEN".into(), "s+/".into(), "HIDDEN-t".into(), end).unwrap();
    let address = client.console_address(&keys, "eu-west-1", hours).await;
    let asked = asked.lock().unwrap().clone();
    (address, asked)
}

fn token(_: &Request) -> Answer {
    Answer::Ok(r#"{"SigninToken":"HIDDEN+&token"}"#.into())
}

fn refused(_: &Request) -> Answer {
    Answer::Error(400, "", "HIDDEN".into())
}

#[tokio::test]
async fn gets_an_address_with_the_region() {
    let (address, asked) = ask(Some(12), token).await;
    assert_eq!(
        address.unwrap().expose_secret(),
        "https://signin.aws.amazon.com/federation?Action=login&Issuer=Paguri\
         &Destination=https%3A%2F%2Fconsole.aws.amazon.com%2Fconsole%2Fhome%3Fregion%3Deu-west-1\
         &SigninToken=HIDDEN%2B%26token"
    );
    let [request] = &asked[..] else {
        panic!("one request")
    };
    assert_eq!(request.url, "https://signin.aws.amazon.com/federation");
    assert_eq!(
        request.body,
        "Action=getSigninToken&SessionDuration=43200&Session=%7B%22sessionId%22%3A%22ASIAHIDDEN\
         %22%2C%22sessionKey%22%3A%22s%2B%2F%22%2C%22sessionToken%22%3A%22HIDDEN-t%22%7D"
    );
}

#[tokio::test]
async fn asks_again_without_a_length_that_aws_refuses() {
    let has_length = |r: &Request| r.body.contains("SessionDuration");
    let (address, asked) = ask(Some(1), move |request| match has_length(request) {
        true => refused(request),
        false => token(request),
    })
    .await;
    assert!(address.is_ok());
    assert_eq!(
        asked.iter().map(has_length).collect::<Vec<_>>(),
        [true, false]
    );

    let (address, asked) = ask(None, token).await;
    assert!(address.is_ok() && asked.len() == 1 && !has_length(&asked[0]));
}

#[tokio::test]
async fn says_what_went_wrong_without_what_was_sent() {
    type Answers = fn(&Request) -> Answer;
    let busy: Answers = |_| Answer::Error(503, "", "HIDDEN".into());
    let nothing: Answers = |_| Answer::Ok(r#"{"SigninToken":HIDDEN}"#.into());
    let no_token = Error::Unexpected("no sign-in token in it".into());
    for (answer, expected, times) in [
        (refused as Answers, Error::ConsoleRefused, 2),
        (busy, Error::SlowedDown, 1),
        (|_| Answer::NoConnection, Error::NoNetwork, 1),
        (nothing, no_token, 1),
    ] {
        let (address, asked) = ask(Some(1), answer).await;
        let error = address.unwrap_err();
        assert_eq!((&error, asked.len()), (&expected, times));
        assert!(!format!("{error} {error:?}").contains("HIDDEN"));
    }
}
