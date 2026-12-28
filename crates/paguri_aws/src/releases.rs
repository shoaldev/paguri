//! Which versions of Paguri there are, and their files. Not AWS, but the same way out: through a
//! proxy, with the connector of the SDK (011, research R6; 014, research R1).

use std::fs::File;
use std::io::Write as _;
use std::path::Path;
use std::time::Duration;

use aws_smithy_runtime_api::client::http::HttpConnector as _;
use aws_smithy_runtime_api::client::orchestrator::HttpRequest;
use aws_smithy_types::body::SdkBody;
use aws_smithy_types::byte_stream::ByteStream;
use serde::Deserialize;

use crate::console::connector;
use crate::{Client, Error, NAME, Result};

/// GitHub shows no drafts here.
const RELEASES: &str = "https://api.github.com/repos/shoaldev/paguri/releases?per_page=30";
const FILES: &str = "https://github.com/shoaldev/paguri/releases/download";
/// Of one file.
const LONGEST_DOWNLOAD: Duration = Duration::from_secs(30 * 60);
/// GitHub sends on to the place where the files are.
const MOST_ADDRESSES: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// Such as `v0.1.0`.
    pub tag: String,
    /// Their names.
    pub files: Vec<String>,
}

#[derive(Deserialize)]
struct Listed {
    tag_name: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
}

/// It says that it comes from Paguri, which GitHub asks for, and nothing else.
fn request(address: &str) -> Result<HttpRequest> {
    let mut request = HttpRequest::new(SdkBody::empty());
    let set = request.set_uri(address);
    set.map_err(|_| Error::Unexpected("no request".into()))?;
    request.headers_mut().insert("user-agent", NAME);
    Ok(request)
}

impl Client {
    pub async fn releases(&self) -> Result<Vec<Release>> {
        let (status, body) = self.call(request(RELEASES)?).await?;
        if status != 200 {
            return Err(Error::Unexpected(format!("HTTP {status}")));
        }
        let releases: Vec<Listed> = serde_json::from_slice(&body)
            .map_err(|_| Error::Unexpected("no list of releases".into()))?;
        let release = |r: Listed| Release {
            tag: r.tag_name,
            files: r.assets.into_iter().map(|a| a.name).collect(),
        };
        Ok(releases.into_iter().map(release).collect())
    }

    /// Writes this file of a release to `to`. One of more than `most` bytes is an error; what was
    /// written until then stays.
    pub async fn download(&self, tag: &str, file: &str, to: &Path, most: u64) -> Result<()> {
        let download = self.follow(format!("{FILES}/{tag}/{file}"), to, most);
        let done = tokio::time::timeout(LONGEST_DOWNLOAD, download).await;
        done.map_err(|_| Error::NoNetwork)?
    }

    async fn follow(&self, mut address: String, to: &Path, most: u64) -> Result<()> {
        let connector = self.plain.clone().unwrap_or_else(connector);
        for _ in 0..MOST_ADDRESSES {
            if !address.starts_with("https://") {
                return Err(Error::Unexpected("an address without https".into()));
            }
            let answer = connector.call(request(&address)?).await;
            let answer = answer.map_err(|_| Error::NoNetwork)?;
            match answer.status().as_u16() {
                200 => return write(ByteStream::new(answer.into_body()), to, most).await,
                status @ 300..400 => {
                    let next = answer.headers().get("location");
                    let next = next.ok_or_else(|| Error::Unexpected(format!("HTTP {status}")))?;
                    address = next.to_owned();
                }
                status => return Err(Error::Unexpected(format!("HTTP {status}"))),
            }
        }
        Err(Error::Unexpected("too many addresses".into()))
    }
}

async fn write(mut body: ByteStream, to: &Path, most: u64) -> Result<()> {
    let not_written = |e: std::io::Error| Error::Unexpected(format!("not written: {}", e.kind()));
    let mut file = File::create(to).map_err(not_written)?;
    let mut written = 0;
    while let Some(piece) = body.next().await {
        let piece = piece.map_err(|_| Error::NoNetwork)?;
        written += piece.len() as u64;
        if written > most {
            return Err(Error::Unexpected("the file is too big".into()));
        }
        file.write_all(&piece).map_err(not_written)?;
    }
    file.sync_all().map_err(not_written)
}
