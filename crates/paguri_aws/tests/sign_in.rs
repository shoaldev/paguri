//! Signing in against a stand-in for AWS. Tokio's time is paused, so nothing waits.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use paguri_aws::stand_in::{Answer, Request};
use paguri_aws::{Client, Code, Error, Result, SignIn};
use secrecy::ExposeSecret;
use serde_json::{Value, json};
use tokio::time::Instant;

const URL: &str = "https://example.awsapps.com/start";

fn ok(body: Value) -> Answer {
    Answer::Ok(body.to_string())
}

fn error(status: u16, name: &'static str) -> Answer {
    Answer::Error(status, name, r#"{"message":"HIDDEN"}"#.into())
}

fn token() -> Answer {
    ok(json!({"accessToken": "HIDDEN-a", "refreshToken": "HIDDEN-r", "expiresIn": 3600}))
}

type Asked = Arc<Mutex<Vec<(Instant, Request)>>>;

/// AWS that lets the sign-in begin and then gives these answers to the wait, one after the other.
fn aws(answers: Vec<Answer>) -> (Client, Asked) {
    let asked = Asked::default();
    let requests = asked.clone();
    let answers = Mutex::new(answers.into_iter());
    let client = Client::stand_in("eu-west-1", move |request| {
        let answer = if request.url.ends_with("/client/register") {
            ok(json!({"clientId": "id", "clientSecret": "HIDDEN-c"}))
        } else if request.url.ends_with("/device_authorization") {
            ok(json!({
                "deviceCode": "HIDDEN-d", "userCode": "KQWX-PLMD", "interval": 2, "expiresIn": 600,
                "verificationUriComplete": "https://example.awsapps.com/start/#/device?user_code=KQWX-PLMD",
            }))
        } else {
            let next = answers.lock().unwrap().next();
            next.unwrap_or_else(|| error(400, "AuthorizationPendingException"))
        };
        requests.lock().unwrap().push((Instant::now(), request));
        async { answer }
    });
    (client, asked)
}

async fn sign_in(client: &Client) -> (Result<SignIn>, Option<Code>) {
    let mut code = None;
    let result = client.sign_in(URL, |c| code = Some(c)).await;
    (result, code)
}

#[tokio::test(start_paused = true)]
async fn shows_the_code_and_waits_at_the_pace_of_aws() {
    let (client, asked) = aws(vec![
        error(400, "AuthorizationPendingException"),
        error(400, "SlowDownException"),
        error(400, "AuthorizationPendingException"),
        token(),
    ]);
    let (result, code) = sign_in(&client).await;
    let sign_in = result.unwrap();
    assert_eq!(sign_in.access_token.expose_secret(), "HIDDEN-a");
    assert_eq!(sign_in.refresh_token.unwrap().expose_secret(), "HIDDEN-r");
    let code = code.unwrap();
    assert_eq!(code.code, "KQWX-PLMD");
    assert!(code.url.ends_with("user_code=KQWX-PLMD"));

    let asked = asked.lock().unwrap();
    let pauses: Vec<_> = asked[1..]
        .windows(2)
        .map(|two| (two[1].0 - two[0].0).as_secs())
        .collect();
    assert_eq!(pauses, [2, 2, 7, 7]);
}

#[tokio::test(start_paused = true)]
async fn aws_sees_the_name_paguri() {
    let (client, asked) = aws(vec![token()]);
    sign_in(&client).await.0.unwrap();
    let asked = asked.lock().unwrap();
    let registration: Value = serde_json::from_str(&asked[0].1.body).unwrap();
    assert_eq!(registration["clientName"], "Paguri");
    assert_eq!(registration["scopes"], json!(["sso:account:access"]));
    for (_, request) in asked.iter() {
        assert!(request.user_agent.contains("app/Paguri"), "{request:?}");
        let host = "https://oidc.eu-west-1.amazonaws.com/";
        assert!(request.url.starts_with(host), "{request:?}");
    }
    let start: Value = serde_json::from_str(&asked[1].1.body).unwrap();
    assert_eq!(start["startUrl"], URL);
}

#[tokio::test(start_paused = true)]
async fn a_network_that_goes_away_does_not_end_the_wait() {
    let gone = (0..6).map(|_| Answer::NoConnection);
    let (client, _) = aws(gone.chain([token()]).collect());
    assert!(sign_in(&client).await.0.is_ok());
}

#[tokio::test(start_paused = true)]
async fn says_why_there_is_no_sign_in() {
    for (answer, expected) in [
        (error(400, "AccessDeniedException"), Error::AccessDenied),
        (error(400, "ExpiredTokenException"), Error::TimedOut),
        (
            error(400, "InvalidScopeException"),
            Error::Unexpected("InvalidScopeException".into()),
        ),
    ] {
        let (client, _) = aws(vec![answer]);
        assert_eq!(sign_in(&client).await.0.unwrap_err(), expected);
    }
}

#[tokio::test(start_paused = true)]
async fn stops_waiting_when_the_time_ends() {
    let (client, _) = aws(Vec::new());
    let start = Instant::now();
    assert_eq!(sign_in(&client).await.0.unwrap_err(), Error::TimedOut);
    assert_eq!(start.elapsed().as_secs(), 600);
}

#[tokio::test(start_paused = true)]
async fn cancelling_stops_the_requests() {
    let (client, asked) = aws(Vec::new());
    let ten_seconds = Duration::from_secs(10);
    let result = tokio::time::timeout(ten_seconds, sign_in(&client)).await;
    assert!(result.is_err());
    let before = asked.lock().unwrap().len();
    tokio::time::sleep(Duration::from_secs(100)).await;
    assert_eq!(asked.lock().unwrap().len(), before);
}

#[tokio::test(start_paused = true)]
async fn a_wrong_url_or_region_is_not_a_missing_network() {
    // The region is there, the portal is not.
    let client = Client::stand_in("eu-west-1", |request| async move {
        match request.url.ends_with("/client/register") {
            true => ok(json!({"clientId": "id", "clientSecret": "s"})),
            false => error(400, "InvalidRequestException"),
        }
    });
    let wrong_url = sign_in(&client).await.0.unwrap_err();
    assert!(wrong_url.to_string().contains("no portal"), "{wrong_url}");

    // No such region; the rest of AWS answers.
    let client = Client::stand_in("eu-wst-1", |request| async move {
        match request.url.contains("eu-wst-1") {
            true => Answer::NoConnection,
            false => ok(json!({"clientId": "id", "clientSecret": "s"})),
        }
    });
    assert_eq!(sign_in(&client).await.0.unwrap_err(), wrong_url);

    let client = Client::stand_in("eu-west-1", |_| async { Answer::NoConnection });
    assert_eq!(sign_in(&client).await.0.unwrap_err(), Error::NoNetwork);
}

#[tokio::test(start_paused = true)]
async fn an_address_that_is_not_https_is_not_opened() {
    let client = Client::stand_in("eu-west-1", |request| async move {
        match request.url.ends_with("/client/register") {
            true => ok(json!({"clientId": "id", "clientSecret": "s"})),
            false => ok(json!({
                "deviceCode": "d", "userCode": "u", "expiresIn": 600,
                "verificationUriComplete": "file:///etc/passwd",
            })),
        }
    });
    let (result, code) = sign_in(&client).await;
    assert!(matches!(result.unwrap_err(), Error::Unexpected(_)));
    assert_eq!(code, None);
}

#[tokio::test(start_paused = true)]
async fn extends_a_sign_in() {
    let (client, asked) = aws(vec![
        token(),
        // Without a new refresh token the old one stays.
        ok(json!({"accessToken": "HIDDEN-b", "expiresIn": 3600})),
        error(400, "InvalidGrantException"),
    ]);
    let first = sign_in(&client).await.0.unwrap();
    let second = client.extend(&first).await.unwrap();
    assert_eq!(second.access_token.expose_secret(), "HIDDEN-b");
    assert_eq!(second.refresh_token.unwrap().expose_secret(), "HIDDEN-r");
    let body = asked.lock().unwrap().last().unwrap().1.body.clone();
    assert!(body.contains(r#""grantType":"refresh_token""#), "{body}");
    assert_eq!(client.extend(&first).await.unwrap_err(), Error::NotSignedIn);

    let never = SignIn {
        refresh_token: None,
        ..first
    };
    assert_eq!(client.extend(&never).await.unwrap_err(), Error::NotSignedIn);
}

#[tokio::test(start_paused = true)]
async fn no_secret_comes_out() {
    let (client, _) = aws(vec![token()]);
    let said = format!("{:?}", sign_in(&client).await);
    assert!(said.contains("KQWX-PLMD"));
    assert!(!said.contains("HIDDEN"), "{said}");
}
