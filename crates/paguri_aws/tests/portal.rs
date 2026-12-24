//! Accounts, roles, keys and signing out, against a stand-in for AWS.

use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use paguri_aws::stand_in::{Answer, Request};
use paguri_aws::{Client, Error};
use paguri_core::keys::Keys;
use secrecy::SecretString;
use serde_json::{Value, json};
use tokio::time::Instant;

fn ok(body: Value) -> Answer {
    Answer::Ok(body.to_string())
}

/// With what was sent in the text, as AWS might.
fn error(status: u16, name: &'static str) -> Answer {
    Answer::Error(status, name, r#"{"message":"HIDDEN-token"}"#.into())
}

fn access_token() -> SecretString {
    "HIDDEN-token".into()
}

async fn keys(client: &Client) -> Result<Keys, Error> {
    client
        .keys(&access_token(), "111122223333", "ReadOnlyAccess")
        .await
}

/// The value of a parameter in the URL.
fn parameter<'a>(request: &'a Request, name: &str) -> Option<&'a str> {
    let (_, query) = request.url.split_once('?')?;
    let mut pairs = query.split('&').filter_map(|pair| pair.split_once('='));
    pairs.find(|(n, _)| *n == name).map(|(_, value)| value)
}

/// 200 accounts in pages of 60, each with two roles on a page of their own.
fn many(request: &Request) -> Answer {
    let page: usize = parameter(request, "next_token").map_or(0, |t| t.parse().unwrap());
    if request.url.contains("/assignment/accounts") {
        let accounts = (page * 60..200.min((page + 1) * 60)).map(
            |n| json!({"accountId": format!("{n:012}"), "accountName": format!("Shop {n:03}")}),
        );
        let next = (page < 3).then(|| (page + 1).to_string());
        return ok(json!({"accountList": accounts.collect::<Vec<_>>(), "nextToken": next}));
    }
    let role = ["ReadOnlyAccess", "AdministratorAccess"][page];
    let next = (page == 0).then_some("1");
    ok(json!({"roleList": [{"roleName": role}], "nextToken": next}))
}

#[tokio::test(start_paused = true)]
async fn lists_200_accounts_five_at_a_time() {
    let (now, most, count) = <(Arc<AtomicUsize>, Arc<AtomicUsize>, Arc<AtomicUsize>)>::default();
    let (running, highest, requests) = (now, most.clone(), count.clone());
    let client = Client::stand_in("eu-west-1", move |request| {
        let running = running.clone();
        highest.fetch_max(running.fetch_add(1, SeqCst) + 1, SeqCst);
        // Every 20th is told to slow down.
        let slow = requests.fetch_add(1, SeqCst) % 20 == 7;
        async move {
            assert_eq!(request.access_token.as_deref(), Some("HIDDEN-token"));
            tokio::time::sleep(Duration::from_millis(200)).await;
            running.fetch_sub(1, SeqCst);
            match slow {
                true => error(429, "TooManyRequestsException"),
                false => many(&request),
            }
        }
    });
    let start = Instant::now();
    let roles = client.roles(&access_token()).await.unwrap();
    let took = start.elapsed();
    assert_eq!(roles.len(), 400);
    assert!(roles.is_sorted());
    assert_eq!(roles[1].role, "ReadOnlyAccess");
    assert_eq!(roles[399].account_name, "Shop 199");
    assert_eq!(most.load(SeqCst), 5);
    assert!(took < Duration::from_secs(30), "{took:?}");
}

/// All tries together take longer than one call for keys may.
#[tokio::test(start_paused = true)]
async fn a_slow_and_busy_aws_is_not_a_missing_network() {
    let client = Client::stand_in("eu-west-1", |_| async {
        tokio::time::sleep(Duration::from_secs(10)).await;
        error(429, "TooManyRequestsException")
    });
    let answer = client.roles(&access_token()).await;
    assert_eq!(answer, Err(Error::SlowedDown));
}

#[tokio::test(start_paused = true)]
async fn no_account_is_not_a_failure() {
    let client = Client::stand_in("eu-west-1", |_| async { ok(json!({"accountList": []})) });
    assert_eq!(client.roles(&access_token()).await, Ok(Vec::new()));
}

#[tokio::test(start_paused = true)]
async fn a_list_that_is_not_whole_is_a_failure() {
    let client = Client::stand_in("eu-west-1", |request| async move {
        match parameter(&request, "account_id") {
            Some("000000000130") => error(401, "UnauthorizedException"),
            _ => many(&request),
        }
    });
    let result = client.roles(&access_token()).await;
    assert_eq!(result.unwrap_err(), Error::NotSignedIn);
}

fn with_keys(ends_at: SystemTime) -> Client {
    let ends_at = ends_at.duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
    Client::stand_in("eu-west-1", move |request| async move {
        assert_eq!(parameter(&request, "account_id"), Some("111122223333"));
        assert_eq!(parameter(&request, "role_name"), Some("ReadOnlyAccess"));
        ok(json!({"roleCredentials": {
            "accessKeyId": "ASIAHIDDEN", "secretAccessKey": "HIDDEN", "sessionToken": "HIDDEN",
            "expiration": ends_at,
        }}))
    })
}

#[tokio::test]
async fn gets_the_keys_of_a_role() {
    let ends_at = SystemTime::now() + Duration::from_secs(3600);
    let client = with_keys(ends_at);
    let keys = keys(&client).await.unwrap();
    let difference = ends_at.duration_since(keys.ends_at()).unwrap();
    assert!(difference < Duration::from_millis(1));
    assert!(!format!("{keys:?}").contains("HIDDEN"));
}

#[tokio::test]
async fn keys_that_have_ended_mean_a_wrong_clock() {
    let client = with_keys(SystemTime::now() - Duration::from_secs(3600));
    let error = keys(&client).await.unwrap_err();
    assert!(error.to_string().contains("clock"), "{error}");
}

#[tokio::test(start_paused = true)]
async fn every_answer_has_its_kind_and_no_text_of_aws() {
    let unexpected = |text: &str| Error::Unexpected(text.into());
    type Make = fn() -> Answer;
    let cases: [(Make, Error); 9] = [
        (|| error(401, "UnauthorizedException"), Error::NotSignedIn),
        (|| error(403, "ForbiddenException"), Error::AccessDenied),
        (
            || error(404, "ResourceNotFoundException"),
            Error::AccessDenied,
        ),
        (|| error(429, "TooManyRequestsException"), Error::SlowedDown),
        (|| error(503, "ServiceUnavailable"), Error::SlowedDown),
        (|| Answer::NoConnection, Error::NoNetwork),
        (
            || error(400, "InvalidRequestException"),
            unexpected("InvalidRequestException"),
        ),
        // A proxy that answers for AWS.
        (
            || Answer::Error(407, "", "<html>HIDDEN".into()),
            unexpected("HTTP 407"),
        ),
        (|| ok(json!({})), unexpected("no keys in it")),
    ];
    for (answer, expected) in cases {
        let client = Client::stand_in("eu-west-1", move |_| async move { answer() });
        let error = keys(&client).await.unwrap_err();
        assert!(!format!("{error} {error:?}").contains("HIDDEN"));
        assert_eq!(error, expected);
    }
}

#[tokio::test(start_paused = true)]
async fn an_answer_that_never_comes_is_no_network() {
    let client = Client::stand_in("eu-west-1", |_| std::future::pending());
    assert_eq!(keys(&client).await.unwrap_err(), Error::NoNetwork);
}

#[tokio::test(start_paused = true)]
async fn signs_out() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let requests = asked.clone();
    let client = Client::stand_in("eu-west-1", move |request| {
        requests.lock().unwrap().push(request);
        async { Answer::Ok(String::new()) }
    });
    client.sign_out(&access_token()).await.unwrap();
    let request = asked.lock().unwrap()[0].clone();
    assert!(request.url.ends_with("/logout"), "{request:?}");
    assert_eq!(request.access_token.as_deref(), Some("HIDDEN-token"));

    let ended = || async { error(401, "UnauthorizedException") };
    let client = Client::stand_in("eu-west-1", move |_| ended());
    assert_eq!(client.sign_out(&access_token()).await, Ok(()));
}
