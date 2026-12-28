//! Answers in place of AWS, for tests: no socket is opened.

use std::fmt;
use std::pin::Pin;
use std::sync::Arc;

use aws_smithy_runtime_api::client::http::{
    HttpClient, HttpConnector, HttpConnectorFuture, HttpConnectorSettings, SharedHttpConnector,
};
use aws_smithy_runtime_api::client::orchestrator::{HttpRequest, HttpResponse};
use aws_smithy_runtime_api::client::result::ConnectorError;
use aws_smithy_runtime_api::client::runtime_components::RuntimeComponents;
use aws_smithy_runtime_api::shared::IntoShared;
use aws_smithy_types::body::SdkBody;

use crate::Client;

/// A request as AWS would get it.
#[derive(Debug, Clone)]
pub struct Request {
    /// With `https://`, the host and the query.
    pub url: String,
    pub body: String,
    pub access_token: Option<String>,
    pub user_agent: String,
    /// The ID of the key.
    pub signed_by: Option<String>,
}

pub enum Answer {
    Ok(String),
    File(Vec<u8>),
    /// Sends on to this address.
    Elsewhere(&'static str),
    /// The status, the name of the error, and its text.
    Error(u16, &'static str, String),
    NoConnection,
}

type AnswerFuture = Pin<Box<dyn Future<Output = Answer> + Send>>;

#[derive(Clone)]
struct StandIn(Arc<dyn Fn(Request) -> AnswerFuture + Send + Sync>);

impl Client {
    pub fn stand_in<F>(region: &str, answer: impl Fn(Request) -> F + Send + Sync + 'static) -> Self
    where
        F: Future<Output = Answer> + Send + 'static,
    {
        let stand_in = StandIn(Arc::new(move |request| Box::pin(answer(request))));
        let plain = stand_in.clone().into_shared();
        Self::with(region, Some(stand_in.into_shared()), Some(plain))
    }
}

impl fmt::Debug for StandIn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("StandIn")
    }
}

impl HttpConnector for StandIn {
    fn call(&self, request: HttpRequest) -> HttpConnectorFuture {
        let header = |name| request.headers().get(name).map(str::to_owned);
        let body = request.body().bytes().unwrap_or_default();
        let signature = header("authorization").unwrap_or_default();
        let signed_by = signature.split_once("Credential=").map(|(_, rest)| rest);
        let signed_by = signed_by.and_then(|rest| rest.split('/').next());
        let answer = (self.0)(Request {
            url: request.uri().to_owned(),
            body: String::from_utf8_lossy(body).into_owned(),
            access_token: header("x-amz-sso_bearer_token"),
            user_agent: header("x-amz-user-agent").unwrap_or_default(),
            signed_by: signed_by.map(str::to_owned),
        });
        HttpConnectorFuture::new(async move {
            let (status, header, body) = match answer.await {
                Answer::NoConnection => return Err(ConnectorError::io("no connection".into())),
                Answer::Ok(body) => (200, None, body.into_bytes()),
                Answer::File(body) => (200, None, body),
                Answer::Elsewhere(address) => (302, Some(("location", address)), Vec::new()),
                Answer::Error(status, name, body) => {
                    (status, Some(("x-amzn-errortype", name)), body.into_bytes())
                }
            };
            let status = status.try_into().expect("a status of HTTP");
            let mut response = HttpResponse::new(status, SdkBody::from(body));
            if let Some((name, value)) = header {
                response.headers_mut().insert(name, value);
            }
            Ok(response)
        })
    }
}

impl HttpClient for StandIn {
    fn http_connector(
        &self,
        _: &HttpConnectorSettings,
        _: &RuntimeComponents,
    ) -> SharedHttpConnector {
        self.clone().into_shared()
    }
}
