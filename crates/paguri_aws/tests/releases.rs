//! 011: which versions of Paguri there are.

use std::sync::{Arc, Mutex};

use paguri_aws::stand_in::Answer;
use paguri_aws::{Client, Error};

async fn ask(answer: fn() -> Answer) -> (Result<Vec<String>, Error>, Vec<String>) {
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
        Answer::Ok(r#"[{"tag_name": "v0.2.0", "draft": false}, {"tag_name": "v0.1.0"}]"#.into())
    })
    .await;
    assert_eq!(tags.unwrap(), ["v0.2.0", "v0.1.0"]);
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
