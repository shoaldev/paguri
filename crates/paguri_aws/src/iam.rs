//! Keys for an IAM User and for a role that other keys assume (007).

use std::time::SystemTime;

use aws_sdk_sts::config::Credentials;
use aws_sdk_sts::error::ProvideErrorMetadata;
use aws_sdk_sts::types::Credentials as Received;
use paguri_core::keys::{AccessKeys, Keys};
use secrecy::{ExposeSecret, SecretString};

use crate::{Client, Error, NO_LONGER, Result};

const HALF_A_DAY: i32 = 12 * 3600;
/// The most that AWS allows for a role that a role assumes, and what every role allows.
const HOUR: i32 = 3600;

/// What the MFA device of a user shows.
pub struct MfaCode<'a> {
    pub device: &'a str,
    pub code: &'a SecretString,
}

impl Client {
    /// Keys of twelve hours. A code works once.
    pub async fn keys_of_user(&self, keys: &AccessKeys, mfa: Option<MfaCode<'_>>) -> Result<Keys> {
        let with_code = mfa.is_some();
        let credentials = credentials(keys.id(), keys.secret(), None);
        let answer = self
            .sts
            .get_session_token()
            .duration_seconds(HALF_A_DAY)
            .set_serial_number(mfa.as_ref().map(|m| m.device.to_owned()))
            .set_token_code(mfa.map(|m| m.code.expose_secret().to_owned()))
            .customize()
            .config_override(aws_sdk_sts::Config::builder().credentials_provider(credentials))
            .send()
            .await;
        let answer =
            answer.map_err(
                |error| match error.as_service_error().and_then(|e| e.code()) {
                    // AWS does not say whether the code or the device is wrong.
                    Some("AccessDenied") if with_code => Error::WrongCode,
                    code => refused(code).unwrap_or_else(|| error.into()),
                },
            )?;
        received(answer.credentials())
    }

    /// Keys of one hour, for the role that `keys` may assume.
    pub async fn keys_of_role(
        &self,
        keys: &Keys,
        role_arn: &str,
        session_name: &str,
    ) -> Result<Keys> {
        let token = Some(keys.session_token());
        let credentials = credentials(keys.access_key_id(), keys.secret_access_key(), token);
        let answer = self
            .sts
            .assume_role()
            .role_arn(role_arn)
            .role_session_name(session_name)
            .duration_seconds(HOUR)
            .customize()
            .config_override(aws_sdk_sts::Config::builder().credentials_provider(credentials))
            .send()
            .await;
        let answer =
            answer.map_err(
                |error| match error.as_service_error().and_then(|e| e.code()) {
                    Some("AccessDenied") => Error::RoleRefused,
                    // They are new, so the clock is wrong.
                    Some("ExpiredToken" | "ExpiredTokenException") => NO_LONGER,
                    code => refused(code).unwrap_or_else(|| error.into()),
                },
            )?;
        received(answer.credentials())
    }
}

/// For the one request that they are given to.
fn credentials(
    id: &SecretString,
    secret: &SecretString,
    token: Option<&SecretString>,
) -> Credentials {
    let token = token.map(|t| t.expose_secret().to_owned());
    Credentials::new(id.expose_secret(), secret.expose_secret(), token, None, "")
}

/// What both calls have in common.
fn refused(code: Option<&str>) -> Option<Error> {
    match code? {
        "InvalidClientTokenId" | "SignatureDoesNotMatch" => Some(Error::KeysRefused),
        "RegionDisabledException" => Some(Error::RegionOff),
        _ => None,
    }
}

/// The keys in an answer of STS.
pub(crate) fn received(keys: Option<&Received>) -> Result<Keys> {
    let no_keys = || Error::Unexpected("no keys in it".into());
    let keys = keys.ok_or_else(no_keys)?;
    let ends_at = SystemTime::try_from(*keys.expiration()).map_err(|_| no_keys())?;
    if ends_at <= SystemTime::now() {
        return Err(NO_LONGER);
    }
    Keys::new(
        keys.access_key_id().into(),
        keys.secret_access_key().into(),
        keys.session_token().into(),
        ends_at,
    )
    .map_err(|_| no_keys())
}
