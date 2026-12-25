//! Which versions of Paguri there are. Not AWS, but the same way out: through a proxy, with the
//! connector of the SDK (011, research R6).

use aws_smithy_runtime_api::client::orchestrator::HttpRequest;
use aws_smithy_types::body::SdkBody;
use serde::Deserialize;

use crate::{Client, Error, NAME, Result};

/// GitHub shows no drafts here.
const RELEASES: &str = "https://api.github.com/repos/shoaldev/paguri/releases?per_page=30";

#[derive(Deserialize)]
struct Release {
    tag_name: String,
}

impl Client {
    /// The tags of the releases, such as `v0.1.0`. The request says that it comes from Paguri, which
    /// GitHub asks for, and nothing else.
    pub async fn releases(&self) -> Result<Vec<String>> {
        let no_request = || Error::Unexpected("no request".into());
        let mut request = HttpRequest::new(SdkBody::empty());
        request.set_uri(RELEASES).map_err(|_| no_request())?;
        request.headers_mut().insert("user-agent", NAME);
        let (status, body) = self.call(request).await?;
        if status != 200 {
            return Err(Error::Unexpected(format!("HTTP {status}")));
        }
        let releases: Vec<Release> = serde_json::from_slice(&body)
            .map_err(|_| Error::Unexpected("no list of releases".into()))?;
        Ok(releases.into_iter().map(|r| r.tag_name).collect())
    }
}
