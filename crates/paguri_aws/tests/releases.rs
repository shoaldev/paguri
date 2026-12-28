//! 011: which versions of Paguri there are.

use std::sync::{Arc, Mutex};

use paguri_aws::stand_in::Answer;
use paguri_aws::{Client, Error, Release};

async fn ask(answer: fn() -> Answer) -> (Result<Vec<Release>, Error>, Vec<String>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    let client = Client::stand_in("us-east-1", move |request| {
        seen.lock().unwrap().push(format!("{request:?}"));
        async move { answer() }
    });
    let tags = client.releases().await;
    let asked = asked.lock().unwrap().clone();
    (tags, asked)
}

#[tokio::test]
async fn asks_once_and_sends_nothing_else() {
    let (tags, asked) = ask(|| {
        let assets = r#"[{"name": "a.zip", "size": 3}, {"name": "b.zip"}]"#;
        Answer::Ok(format!(
            r#"[{{"tag_name": "v0.2.0", "assets": {assets}}}, {{"tag_name": "v0.1.0"}}]"#
        ))
    })
    .await;
    let release = |tag: &str, files: &[&str]| Release {
        tag: tag.into(),
        files: files.iter().map(ToString::to_string).collect(),
    };
    let expected = [
        release("v0.2.0", &["a.zip", "b.zip"]),
        release("v0.1.0", &[]),
    ];
    assert_eq!(tags.unwrap(), expected);
    let [request] = &asked[..] else {
        panic!("{asked:?}");
    };
    let expected = "Request { url: \"https://api.github.com/repos/shoaldev/paguri/releases?per_page=30\", \
                    body: \"\", access_token: None, user_agent: \"\", signed_by: None }";
    assert_eq!(request, expected);
}

#[tokio::test]
async fn an_answer_that_is_no_list_is_an_error() {
    let refused = || Answer::Error(403, "", r#"{"message": "rate limit"}"#.into());
    assert_eq!(
        ask(refused).await.0,
        Err(Error::Unexpected("HTTP 403".into()))
    );
    let other = ask(|| Answer::Ok("<html>".into())).await.0;
    assert_eq!(other, Err(Error::Unexpected("no list of releases".into())));
    assert_eq!(ask(|| Answer::NoConnection).await.0, Err(Error::NoNetwork));
}

/// What is asked for, and what was written.
async fn get(
    answer: fn(&str) -> Answer,
    most: u64,
) -> (Result<(), Error>, Vec<String>, Option<Vec<u8>>) {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    let client = Client::stand_in("us-east-1", move |request| {
        let answer = answer(&request.url);
        seen.lock().unwrap().push(request.url);
        async { answer }
    });
    let folder = tempfile::tempdir().unwrap();
    let to = folder.path().join("file");
    let done = client.download("v0.2.0", "a.zip", &to, most).await;
    let asked = asked.lock().unwrap().clone();
    (done, asked, std::fs::read(to).ok())
}

const FIRST: &str = "https://github.com/shoaldev/paguri/releases/download/v0.2.0/a.zip";
const SECOND: &str = "https://files.example.com/a";

#[tokio::test]
async fn a_download_goes_where_github_sends_it() {
    let answer = |url: &str| match url {
        FIRST => Answer::Elsewhere(SECOND),
        _ => Answer::File(vec![0, 159, 146]),
    };
    let (done, asked, written) = get(answer, 3).await;
    assert_eq!(done, Ok(()));
    assert_eq!(asked, [FIRST, SECOND]);
    assert_eq!(written.unwrap(), [0, 159, 146]);
    let (done, ..) = get(answer, 2).await;
    assert_eq!(done, Err(Error::Unexpected("the file is too big".into())));
}

#[tokio::test]
async fn a_download_goes_nowhere_else() {
    let (done, asked, written) = get(|_| Answer::Elsewhere("http://example.com/a"), 3).await;
    let error = "an address without https";
    assert_eq!(done, Err(Error::Unexpected(error.into())));
    assert_eq!((asked.len(), written), (1, None));
    let (done, asked, _) = get(|_| Answer::Elsewhere(SECOND), 3).await;
    assert_eq!(done, Err(Error::Unexpected("too many addresses".into())));
    assert_eq!(asked.len(), 5);
    let (done, ..) = get(|_| Answer::Error(404, "", String::new()), 3).await;
    assert_eq!(done, Err(Error::Unexpected("HTTP 404".into())));
    let (done, ..) = get(|_| Answer::NoConnection, 3).await;
    assert_eq!(done, Err(Error::NoNetwork));
}
