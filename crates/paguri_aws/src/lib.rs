//! Calls to AWS. Its library stays in here: what goes in and comes out are our own types.

mod console;
mod iam;
mod portal;
mod releases;
mod saml;
mod sign_in;
#[cfg(feature = "stand-in")]
pub mod stand_in;

use std::time::Duration;

use aws_sdk_sso::config::http::HttpResponse;
use aws_sdk_sso::config::retry::RetryConfig;
use aws_sdk_sso::config::timeout::TimeoutConfig;
use aws_sdk_sso::config::{AppName, BehaviorVersion, Region, SharedHttpClient};
use aws_sdk_sso::error::{ProvideErrorMetadata, SdkError};
use aws_smithy_runtime_api::client::http::SharedHttpConnector;

pub use iam::MfaCode;
pub use releases::Release;
pub use saml::LoginResponse;
pub use sign_in::{Code, SignIn};

/// What AWS and the person see.
const NAME: &str = "Paguri";
/// Of one try; without it an answer that never comes is waited for.
const LONGEST_TRY: Duration = Duration::from_secs(30);
/// Of all tries of one call: less than the minute that a late renewal has.
const LONGEST_CALL: Duration = Duration::from_secs(45);

const TO_BE_REACHED: Duration = Duration::from_secs(5);

const NO_LONGER: Error =
    Error::WrongInput("The keys have ended already. Check the clock of this computer");

pub type Result<T> = std::result::Result<T, Error>;

/// What can go wrong. It never holds a text of AWS, which could repeat what was sent.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("You are not signed in, or the sign-in ended. Sign in again")]
    NotSignedIn,
    #[error("Nobody allowed the sign-in in time. Try again")]
    TimedOut,
    #[error("Access was not allowed")]
    AccessDenied,
    #[error("AWS cannot be reached. Check the network and the proxy")]
    NoNetwork,
    #[error("AWS is busy. Try again in a moment")]
    SlowedDown,
    #[error(
        "The identity provider or the role does not accept it. Check both with your administrator"
    )]
    LoginRefused,
    #[error("Check the clock of this computer, then start again")]
    LoginTooOld,
    #[error("This region is not switched on for the account. Choose another region")]
    RegionOff,
    #[error("The MFA code is not valid. Wait for the next one")]
    WrongCode,
    #[error("AWS does not accept the access keys. Check them, and the clock of this computer")]
    KeysRefused,
    #[error("The trust policy of the role must allow it")]
    RoleRefused,
    #[error("AWS refused to open the web console with the keys of this session")]
    ConsoleRefused,
    #[error("{0}")]
    WrongInput(&'static str),
    /// Only the name of the error.
    #[error("AWS gave an unexpected answer: {0}")]
    Unexpected(String),
}

impl<E: ProvideErrorMetadata> From<SdkError<E, HttpResponse>> for Error {
    fn from(error: SdkError<E, HttpResponse>) -> Self {
        let Some(status) = error.raw_response().map(|r| r.status().as_u16()) else {
            return match error {
                SdkError::ConstructionFailure(_) => Self::Unexpected("no request".into()),
                _ => Self::NoNetwork,
            };
        };
        let code = error.as_service_error().and_then(|e| e.code());
        match (code, status) {
            (Some("InvalidGrantException" | "ExpiredTokenException"), _)
            | (Some("InvalidClientException" | "UnauthorizedClientException"), _)
            | (_, 401) => Self::NotSignedIn,
            (Some("SlowDownException"), _) | (_, 429 | 500..) => Self::SlowedDown,
            (Some("AccessDeniedException" | "ResourceNotFoundException"), _) | (_, 403) => {
                Self::AccessDenied
            }
            (Some(code), _) => Self::Unexpected(code.into()),
            (None, status) => Self::Unexpected(format!("HTTP {status}")),
        }
    }
}

/// AWS in one region.
pub struct Client {
    oidc: aws_sdk_ssooidc::Client,
    portal: aws_sdk_sso::Client,
    sts: aws_sdk_sts::Client,
    /// None: the one of the SDK, which knows `HTTPS_PROXY`.
    http: Option<SharedHttpClient>,
    /// The same, for what no SDK asks.
    plain: Option<SharedHttpConnector>,
}

impl Client {
    pub fn new(region: &str) -> Self {
        Self::with(region, None, None)
    }

    fn with(
        region: &str,
        http: Option<SharedHttpClient>,
        plain: Option<SharedHttpConnector>,
    ) -> Self {
        let mut config = aws_sdk_sso::Config::builder()
            .behavior_version(BehaviorVersion::latest())
            .region(Region::new(region.to_owned()))
            .timeout_config(timeouts());
        config.set_app_name(AppName::new(NAME).ok());
        if http.is_some() {
            config.set_http_client(http.clone());
        }
        Self {
            oidc: oidc(region, http.clone()),
            sts: sts(region, http.clone()),
            portal: aws_sdk_sso::Client::from_conf(config.build()),
            http,
            plain,
        }
    }

    /// Whether AWS gives keys in this region right now, whatever its answer is. The request is an
    /// empty one, and goes the way of every other: also through a proxy.
    pub async fn reachable(&self) -> bool {
        let quick = aws_sdk_sts::Config::builder()
            .retry_config(RetryConfig::disabled())
            .timeout_config(
                TimeoutConfig::builder()
                    .operation_timeout(TO_BE_REACHED)
                    .build(),
            );
        let call = self.sts.assume_role_with_saml().customize();
        match call.config_override(quick).send().await {
            Ok(_) => true,
            Err(error) => error.raw_response().is_some(),
        }
    }
}

fn oidc(region: &str, http: Option<SharedHttpClient>) -> aws_sdk_ssooidc::Client {
    let mut config = aws_sdk_ssooidc::Config::builder()
        .behavior_version(BehaviorVersion::latest())
        .region(Region::new(region.to_owned()))
        .timeout_config(timeouts());
    config.set_app_name(AppName::new(NAME).ok());
    if http.is_some() {
        config.set_http_client(http);
    }
    aws_sdk_ssooidc::Client::from_conf(config.build())
}

/// Without credentials: a login on the page of a company needs none, and the other calls are given
/// theirs one by one.
fn sts(region: &str, http: Option<SharedHttpClient>) -> aws_sdk_sts::Client {
    let mut config = aws_sdk_sts::Config::builder()
        .behavior_version(BehaviorVersion::latest())
        .region(Region::new(region.to_owned()))
        .timeout_config(timeouts());
    config.set_app_name(AppName::new(NAME).ok());
    if http.is_some() {
        config.set_http_client(http);
    }
    aws_sdk_sts::Client::from_conf(config.build())
}

fn timeouts() -> TimeoutConfig {
    TimeoutConfig::builder()
        .operation_attempt_timeout(LONGEST_TRY)
        .operation_timeout(LONGEST_CALL)
        .build()
}
