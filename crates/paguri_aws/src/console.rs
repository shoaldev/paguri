//! The address of the web console for a role (010, research R1 and R2).

use aws_smithy_http_client::Connector;
use aws_smithy_http_client::proxy::ProxyConfig;
use aws_smithy_http_client::tls::{Provider, rustls_provider::CryptoMode};
use aws_smithy_runtime_api::client::http::{HttpConnector as _, SharedHttpConnector};
use aws_smithy_runtime_api::client::orchestrator::HttpRequest;
use aws_smithy_types::body::SdkBody;
use aws_smithy_types::byte_stream::ByteStream;
use form_urlencoded::Serializer;
use paguri_core::keys::Keys;
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};

use crate::{Client, Error, LONGEST_TRY, NAME, Result};

const SIGN_IN: &str = "https://signin.aws.amazon.com/federation";
const CONSOLE: &str = "https://console.aws.amazon.com/console/home";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionKeys<'a> {
    session_id: &'a str,
    session_key: &'a str,
    session_token: &'a str,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Answer {
    signin_token: SecretString,
}

impl Client {
    /// Opens the console in `region` for whoever has it, for 15 minutes. `hours`: how long the
    /// console lasts then. None, or more than the role allows: as long as the keys.
    pub async fn console_address(
        &self,
        keys: &Keys,
        region: &str,
        hours: Option<u8>,
    ) -> Result<SecretString> {
        let token = match self.sign_in_token(keys, hours).await {
            // AWS does not say that it was the length.
            Err(Error::ConsoleRefused) if hours.is_some() => self.sign_in_token(keys, None).await?,
            token => token?,
        };
        let query = Serializer::new(String::new())
            .append_pair("Action", "login")
            .append_pair("Issuer", NAME)
            .append_pair("Destination", &format!("{CONSOLE}?region={region}"))
            .append_pair("SigninToken", token.expose_secret())
            .finish();
        Ok(format!("{SIGN_IN}?{query}").into())
    }

    async fn sign_in_token(&self, keys: &Keys, hours: Option<u8>) -> Result<SecretString> {
        let (status, body) = self.call(request(keys, hours)?).await?;
        match status {
            200..300 => {}
            429 | 500.. => return Err(Error::SlowedDown),
            400..500 => return Err(Error::ConsoleRefused),
            status => return Err(Error::Unexpected(format!("HTTP {status}"))),
        }
        // Not the message of `serde_json`: it can show what was sent.
        let answer: Answer = serde_json::from_slice(&body)
            .map_err(|_| Error::Unexpected("no sign-in token in it".into()))?;
        Ok(answer.signin_token)
    }

    /// For what no SDK asks: the status and the body.
    pub(crate) async fn call(&self, request: HttpRequest) -> Result<(u16, Vec<u8>)> {
        let connector = self.plain.clone().unwrap_or_else(connector);
        let answer = async {
            let answer = connector.call(request).await;
            let answer = answer.map_err(|_| Error::NoNetwork)?;
            let status = answer.status().as_u16();
            let body = ByteStream::new(answer.into_body()).collect().await;
            Ok((status, body.map_err(|_| Error::NoNetwork)?.to_vec()))
        };
        let answer = tokio::time::timeout(LONGEST_TRY, answer).await;
        answer.map_err(|_| Error::NoNetwork)?
    }
}

/// As the client of the SDK. `default_connector` would not know `HTTPS_PROXY`.
pub(crate) fn connector() -> SharedHttpConnector {
    let tls = Provider::Rustls(CryptoMode::AwsLc);
    let connector = Connector::builder()
        .proxy_config(ProxyConfig::from_env())
        .tls_provider(tls);
    SharedHttpConnector::new(connector.build())
}

fn request(keys: &Keys, hours: Option<u8>) -> Result<HttpRequest> {
    let no_request = || Error::Unexpected("no request".into());
    let session = serde_json::to_string(&SessionKeys {
        session_id: keys.access_key_id().expose_secret(),
        session_key: keys.secret_access_key().expose_secret(),
        session_token: keys.session_token().expose_secret(),
    });
    let mut form = Serializer::new(String::new());
    form.append_pair("Action", "getSigninToken");
    if let Some(hours) = hours {
        let seconds = u32::from(hours) * 3600;
        form.append_pair("SessionDuration", &seconds.to_string());
    }
    form.append_pair("Session", &session.map_err(|_| no_request())?);

    // In the body: proxies write addresses down.
    let mut request = HttpRequest::new(SdkBody::from(form.finish()));
    request.set_method("POST").map_err(|_| no_request())?;
    request.set_uri(SIGN_IN).map_err(|_| no_request())?;
    let headers = request.headers_mut();
    headers.insert("content-type", "application/x-www-form-urlencoded");
    headers.insert("user-agent", NAME);
    Ok(request)
}
