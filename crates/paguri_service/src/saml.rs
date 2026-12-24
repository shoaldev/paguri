//! Keys for sessions that log in on the page of a company (012, contracts/service.md).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use paguri_aws::{Client, LoginResponse};
use paguri_core::address::{Address, AddressId};
use paguri_core::keys::Keys;
use paguri_core::session::{LoginRole, Session, SessionKind};

use crate::browser::{Browser, Closed, Work};
use crate::{AwsError, Error, Source};

/// For a page that may want the person: nobody can see that it does (research R6).
const WITHOUT_PERSON: Duration = Duration::from_secs(15);
/// When the person says that they have logged in.
const AFTER_LOGIN: Duration = Duration::from_secs(30);

#[derive(Clone)]
pub struct Saml {
    browser: Arc<dyn Browser>,
    connect: Arc<dyn Fn(&str) -> Client + Send + Sync>,
    folder: PathBuf,
}

impl Saml {
    /// The browser profiles are kept in `folder`, that of the workspace. `connect` is
    /// `Client::new`, which takes a region; tests pass stand-ins for both.
    pub fn new(
        browser: impl Browser + 'static,
        connect: impl Fn(&str) -> Client + Send + Sync + 'static,
        folder: &Path,
    ) -> Self {
        Self {
            browser: Arc::new(browser),
            connect: Arc::new(connect),
            folder: folder.join("saml"),
        }
    }

    /// Gets the keys of federated sessions, without a window; `others` those of the rest.
    pub fn source(&self, others: Source) -> Source {
        let saml = self.clone();
        Arc::new(move |workspace, session| {
            let address = session.address().and_then(|id| workspace.address(id));
            let Some(address) = address else {
                return others(workspace, session);
            };
            let response = saml.response(address, WITHOUT_PERSON);
            let saml = saml.clone();
            Box::pin(async move {
                // A page that cannot be reached looks like one that wants the person. The browser
                // starts with the first poll of `response`.
                if !(saml.connect)(&session.region).reachable().await {
                    return Err(AwsError::NoNetwork.into());
                }
                saml.keys(&session, response.await?).await
            })
        })
    }

    pub(crate) fn open(&self, address: &Address) -> Work<Closed> {
        self.browser
            .open(address.url(), &self.profile(address.id()))
    }

    pub(crate) fn show(&self, address: &Address) {
        self.browser
            .show(address.url(), &self.profile(address.id()));
    }

    pub(crate) fn after_login(&self, address: &Address) -> Work<LoginResponse> {
        self.response(address, AFTER_LOGIN)
    }

    pub(crate) fn forget(&self, address: AddressId) -> Work<()> {
        self.browser.forget(&self.profile(address))
    }

    pub(crate) async fn keys(
        &self,
        session: &Session,
        response: LoginResponse,
    ) -> Result<Keys, Error> {
        let SessionKind::Federated {
            role_arn,
            provider_arn,
            ..
        } = &session.kind
        else {
            return Err(Error::LoginNotFinished);
        };
        let role = LoginRole {
            role_arn: role_arn.clone(),
            provider_arn: provider_arn.clone(),
        };
        match response.roles() {
            Some([]) => return Err(Error::NoRole),
            Some(roles) if !roles.contains(&role) => return Err(Error::OtherRoles(roles.to_vec())),
            _ => {}
        }
        let client = (self.connect)(&session.region);
        Ok(client.keys_with_saml(&role, response).await?)
    }

    fn response(&self, address: &Address, time: Duration) -> Work<LoginResponse> {
        let profile = self.profile(address.id());
        self.browser.response(address.url(), &profile, time)
    }

    fn profile(&self, address: AddressId) -> PathBuf {
        self.folder.join(address.number().to_string())
    }
}
