//! What a signed-in person may use: accounts, roles and their keys.

use std::time::{Duration, SystemTime};

use aws_sdk_sso::config::retry::RetryConfig;
use aws_sdk_sso::config::timeout::TimeoutConfig;
use paguri_core::integration::AccountRole;
use paguri_core::keys::Keys;
use secrecy::{ExposeSecret, SecretString};
use tokio::task::JoinSet;

use crate::{Client, Error, NO_LONGER, Result};

const AT_A_TIME: usize = 5;
const PAGE: i32 = 100;
/// With hundreds of accounts AWS asks to slow down more than once.
const TRIES: u32 = 8;

impl Client {
    /// Every role in every account, sorted. Dropping it cancels.
    pub async fn roles(&self, access_token: &SecretString) -> Result<Vec<AccountRole>> {
        let retries = RetryConfig::standard().with_max_attempts(TRIES);
        // Only each try has a limit: the waits between so many are longer than that of a call.
        let timeouts = TimeoutConfig::builder().disable_operation_timeout().build();
        let config = self.portal.config().to_builder();
        let config = config.retry_config(retries).timeout_config(timeouts);
        let portal = aws_sdk_sso::Client::from_conf(config.build());

        let mut accounts = Vec::new();
        let mut pages = portal
            .list_accounts()
            .access_token(access_token.expose_secret())
            .max_results(PAGE)
            .into_paginator()
            .send();
        while let Some(page) = pages.next().await {
            accounts.extend(page?.account_list.unwrap_or_default());
        }

        let mut accounts = accounts.into_iter();
        let mut roles = Vec::new();
        let mut requests = JoinSet::new();
        loop {
            while requests.len() < AT_A_TIME
                && let Some(account) = accounts.next()
            {
                let account_id = account.account_id.unwrap_or_default();
                let account_name = account.account_name.unwrap_or_else(|| account_id.clone());
                let (portal, access_token) = (portal.clone(), access_token.clone());
                requests.spawn(async move {
                    roles_of(&portal, &access_token, account_id, account_name).await
                });
            }
            let Some(done) = requests.join_next().await else {
                break;
            };
            roles.extend(done.map_err(|_| Error::Unexpected("a request broke off".into()))??);
        }
        roles.sort();
        Ok(roles)
    }

    pub async fn keys(
        &self,
        access_token: &SecretString,
        account_id: &str,
        role: &str,
    ) -> Result<Keys> {
        let answer = self
            .portal
            .get_role_credentials()
            .access_token(access_token.expose_secret())
            .account_id(account_id)
            .role_name(role)
            .send()
            .await?;
        let no_keys = || Error::Unexpected("no keys in it".into());
        let keys = answer.role_credentials().ok_or_else(no_keys)?;
        let ends_at = Duration::from_millis(keys.expiration().try_into().unwrap_or(0));
        let ends_at = SystemTime::UNIX_EPOCH + ends_at;
        if ends_at <= SystemTime::now() {
            return Err(NO_LONGER);
        }
        Keys::new(
            keys.access_key_id().unwrap_or_default().into(),
            keys.secret_access_key().unwrap_or_default().into(),
            keys.session_token().unwrap_or_default().into(),
            ends_at,
        )
        .map_err(|_| no_keys())
    }

    /// Ends the sign-in at AWS. Keys that were handed out stay valid until they end.
    pub async fn sign_out(&self, access_token: &SecretString) -> Result<()> {
        let request = self.portal.logout();
        let request = request.access_token(access_token.expose_secret());
        match request.send().await.map_err(Error::from) {
            // It has ended before.
            Ok(_) | Err(Error::NotSignedIn) => Ok(()),
            Err(error) => Err(error),
        }
    }
}

async fn roles_of(
    portal: &aws_sdk_sso::Client,
    access_token: &SecretString,
    account_id: String,
    account_name: String,
) -> Result<Vec<AccountRole>> {
    let mut roles = Vec::new();
    let mut pages = portal
        .list_account_roles()
        .access_token(access_token.expose_secret())
        .account_id(&account_id)
        .max_results(PAGE)
        .into_paginator()
        .send();
    while let Some(page) = pages.next().await {
        let page = page?.role_list.unwrap_or_default();
        roles.extend(page.into_iter().filter_map(|r| r.role_name));
    }
    let of_account = |role| AccountRole {
        account_name: account_name.clone(),
        account_id: account_id.clone(),
        role,
    };
    Ok(roles.into_iter().map(of_account).collect())
}
