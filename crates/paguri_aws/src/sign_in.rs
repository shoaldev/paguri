//! The sign-in in the browser, with a code to compare (OAuth device authorization, RFC 8628).

use std::time::{Duration, SystemTime};

use aws_sdk_ssooidc::operation::create_token::CreateTokenOutput;
use secrecy::{ExposeSecret, SecretString};
use tokio::time::{Instant, sleep_until};

use crate::{Client, Error, NAME, Result, oidc};

const DEVICE_CODE: &str = "urn:ietf:params:oauth:grant-type:device_code";
const REFRESH_TOKEN: &str = "refresh_token";
/// Without it AWS gives no refresh token.
const SCOPE: &str = "sso:account:access";
/// RFC 8628: the pace if none is given, and how much slower to go when asked to.
const PACE: Duration = Duration::from_secs(5);
/// A region that exists, to tell a wrong one from a missing network.
const KNOWN_REGION: &str = "us-east-1";
const NO_PORTAL: Error =
    Error::WrongInput("There is no portal at this address. Check the URL and the region");

/// For the person: open the address and compare the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Code {
    pub code: String,
    /// Always `https://`.
    pub url: String,
}

/// A sign-in, and what is needed to extend it.
#[derive(Debug, Clone)]
pub struct SignIn {
    pub client_id: String,
    pub client_secret: SecretString,
    pub access_token: SecretString,
    /// None if AWS does not allow it to be extended.
    pub refresh_token: Option<SecretString>,
    pub ends_at: SystemTime,
}

impl Client {
    /// Waits until the person has answered in the browser. Dropping it cancels.
    pub async fn sign_in(&self, start_url: &str, show: impl FnOnce(Code)) -> Result<SignIn> {
        let (client_id, client_secret) = match register(&self.oidc).await {
            Err(Error::NoNetwork) => {
                let known = oidc(KNOWN_REGION, self.http.clone());
                let reached = register(&known).await.is_ok();
                return Err(if reached { NO_PORTAL } else { Error::NoNetwork });
            }
            registration => registration?,
        };
        let started = self
            .oidc
            .start_device_authorization()
            .client_id(&client_id)
            .client_secret(client_secret.expose_secret())
            .start_url(start_url)
            .send()
            .await
            .map_err(|e| match e.as_service_error() {
                Some(e) if e.is_invalid_request_exception() => NO_PORTAL,
                _ => e.into(),
            })?;
        let ends_at = Instant::now() + seconds(started.expires_in());
        let mut pace = match started.interval() {
            1.. => seconds(started.interval()),
            _ => PACE,
        };
        let device_code = SecretString::from(started.device_code().ok_or_else(incomplete)?);
        let code = started.user_code().ok_or_else(incomplete)?.to_owned();
        let url = started.verification_uri_complete();
        let url = url.filter(|u| u.starts_with("https://"));
        let url = url.ok_or_else(incomplete)?.to_owned();
        show(Code { code, url });

        loop {
            let next = Instant::now() + pace;
            if next >= ends_at {
                sleep_until(ends_at).await;
                return Err(Error::TimedOut);
            }
            sleep_until(next).await;
            let answer = self
                .oidc
                .create_token()
                .client_id(&client_id)
                .client_secret(client_secret.expose_secret())
                .grant_type(DEVICE_CODE)
                .device_code(device_code.expose_secret())
                .send()
                .await;
            let error = match answer {
                Ok(token) => return signed_in(client_id, client_secret, None, &token),
                Err(error) => error,
            };
            let pending = error.as_service_error();
            if pending.is_some_and(|e| e.is_authorization_pending_exception()) {
                continue;
            }
            match error.into() {
                Error::SlowedDown => pace += PACE,
                // The person may be in the browser still.
                Error::NoNetwork => {}
                // The code is not good any more.
                Error::NotSignedIn => return Err(Error::TimedOut),
                error => return Err(error),
            }
        }
    }

    /// Not signed in: AWS does not allow it, or not any more.
    pub async fn extend(&self, sign_in: &SignIn) -> Result<SignIn> {
        let refresh_token = sign_in.refresh_token.as_ref().ok_or(Error::NotSignedIn)?;
        let token = self
            .oidc
            .create_token()
            .client_id(&sign_in.client_id)
            .client_secret(sign_in.client_secret.expose_secret())
            .grant_type(REFRESH_TOKEN)
            .refresh_token(refresh_token.expose_secret())
            .send()
            .await?;
        let (id, secret) = (sign_in.client_id.clone(), sign_in.client_secret.clone());
        signed_in(id, secret, Some(refresh_token), &token)
    }
}

async fn register(oidc: &aws_sdk_ssooidc::Client) -> Result<(String, SecretString)> {
    let client = oidc
        .register_client()
        .client_name(NAME)
        .client_type("public")
        .scopes(SCOPE)
        .grant_types(DEVICE_CODE)
        .grant_types(REFRESH_TOKEN)
        .send()
        .await?;
    let id = client.client_id().ok_or_else(incomplete)?;
    let secret = client.client_secret().ok_or_else(incomplete)?;
    Ok((id.into(), secret.into()))
}

/// Counted from now, so that a wrong clock does no harm.
fn signed_in(
    client_id: String,
    client_secret: SecretString,
    old_refresh_token: Option<&SecretString>,
    token: &CreateTokenOutput,
) -> Result<SignIn> {
    let refresh_token = token.refresh_token().map(SecretString::from);
    Ok(SignIn {
        client_id,
        client_secret,
        access_token: token.access_token().ok_or_else(incomplete)?.into(),
        refresh_token: refresh_token.or(old_refresh_token.cloned()),
        ends_at: SystemTime::now() + seconds(token.expires_in()),
    })
}

fn incomplete() -> Error {
    Error::Unexpected("something is missing in it".into())
}

fn seconds(seconds: i32) -> Duration {
    Duration::from_secs(seconds.try_into().unwrap_or(0))
}
