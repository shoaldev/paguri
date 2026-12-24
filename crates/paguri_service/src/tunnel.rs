//! Notices that the login window sends a login to AWS, without seeing what is in it (012, research
//! R13): the window reaches the sign-in of AWS through here. It stays encrypted; only the host and
//! the number of bytes are known.

use std::io;

use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;

/// More than this in one connection is a login. One that is only opened in advance sends about
/// 2,000 bytes, a request for a page 1,000 more; a signed response is never below 5,000.
const LOGIN: usize = 6 * 1024;
/// Of the request for a connection.
const HEAD: usize = 8 * 1024;

pub(crate) struct Tunnel(TcpListener);

impl Tunnel {
    pub(crate) async fn new() -> io::Result<Self> {
        TcpListener::bind("127.0.0.1:0").await.map(Self)
    }

    /// For the browser: the sign-in of AWS through here, everything else as without a proxy.
    pub(crate) fn switch(&self) -> io::Result<String> {
        let port = self.0.local_addr()?.port();
        Ok(format!(
            "--proxy-pac-url=data:application/x-ns-proxy-autoconfig,\
             function%20FindProxyForURL(u,h){{return%20h=='signin.aws.amazon.com'||\
             dnsDomainIs(h,'.signin.aws.amazon.com')?'PROXY%20127.0.0.1:{port}':'DIRECT'}}"
        ))
    }

    /// Carries what the window sends until a login is on its way. The rest of that is kept back:
    /// AWS gets one from Paguri. Dropping it ends the connections.
    pub(crate) async fn login(self) {
        let mut connections = JoinSet::new();
        loop {
            tokio::select! {
                client = self.0.accept() => match client {
                    Ok((client, _)) => {
                        connections.spawn(connection(client));
                    }
                    // Too many open files, perhaps: Continue is still there.
                    Err(_) => tokio::time::sleep(std::time::Duration::from_secs(1)).await,
                },
                Some(Ok(true)) = connections.join_next() => return,
            }
        }
    }
}

/// Whether a login was on its way.
async fn connection(mut client: TcpStream) -> bool {
    let Some(host) = asked_for(&mut client).await else {
        return false;
    };
    let Ok(aws) = TcpStream::connect((host, 443)).await else {
        let _ = client.write_all(b"HTTP/1.1 502 Bad Gateway\r\n\r\n").await;
        return false;
    };
    let answered = client.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await;
    answered.is_ok() && carry(client, aws).await
}

/// The host of a request for a connection. Only the sign-in of AWS: nobody else can go through.
async fn asked_for(client: &mut (impl AsyncRead + Unpin)) -> Option<String> {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > HEAD || client.read_buf(&mut head).await.ok()? == 0 {
            return None;
        }
    }
    let head = String::from_utf8(head).ok()?;
    let host = head.strip_prefix("CONNECT ")?.split_once(":443 ")?.0;
    let region = host.strip_suffix(".signin.aws.amazon.com");
    let is_aws = host == "signin.aws.amazon.com" || region.is_some_and(|r| !r.contains('.'));
    is_aws.then(|| host.to_owned())
}

async fn carry(
    client: impl AsyncRead + AsyncWrite + Unpin,
    aws: impl AsyncRead + AsyncWrite + Unpin,
) -> bool {
    let (mut from_client, mut to_client) = tokio::io::split(client);
    let (mut from_aws, mut to_aws) = tokio::io::split(aws);
    let up = async {
        let (mut part, mut sent) = (vec![0; 16 * 1024], 0);
        while let Ok(length @ 1..) = from_client.read(&mut part).await {
            sent += length;
            if sent > LOGIN {
                return;
            }
            if to_aws.write_all(&part[..length]).await.is_err() {
                break;
            }
        }
        // The answer may still come.
        let _ = to_aws.shutdown().await;
        std::future::pending().await
    };
    tokio::select! {
        () = up => true,
        _ = tokio::io::copy(&mut from_aws, &mut to_client) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_the_sign_in_of_aws_can_be_reached() {
        for (request, expected) in [
            (
                "CONNECT signin.aws.amazon.com:443 HTTP/1.1\r\nHost: x\r\n\r\n",
                Some("signin.aws.amazon.com"),
            ),
            (
                "CONNECT eu-west-1.signin.aws.amazon.com:443 HTTP/1.1\r\n\r\n",
                Some("eu-west-1.signin.aws.amazon.com"),
            ),
            ("CONNECT signin.aws.amazon.com:22 HTTP/1.1\r\n\r\n", None),
            ("CONNECT login.example.com:443 HTTP/1.1\r\n\r\n", None),
            (
                "CONNECT signin.aws.amazon.com.example.com:443 HTTP/1.1\r\n\r\n",
                None,
            ),
            (
                "CONNECT example.com/a.signin.aws.amazon.com:443 HTTP/1.1\r\n\r\n",
                None,
            ),
            (
                "GET http://signin.aws.amazon.com:443 HTTP/1.1\r\n\r\n",
                None,
            ),
            ("CONNECT signin.aws.amazon.com:443", None),
        ] {
            let host = asked_for(&mut request.as_bytes()).await;
            assert_eq!(host.as_deref(), expected, "{request}");
        }
        assert_eq!(asked_for(&mut vec![b'a'; 1 << 20].as_slice()).await, None);
    }

    #[tokio::test]
    async fn a_long_message_is_a_login_and_is_kept_back() {
        let (mut browser, client) = tokio::io::duplex(1 << 20);
        let (mut aws, server) = tokio::io::duplex(1 << 20);
        let carried = tokio::spawn(carry(client, server));
        // Opened in advance, and a page asked for.
        browser.write_all(&[1; 3000]).await.unwrap();
        aws.read_exact(&mut [0; 3000]).await.unwrap();
        aws.write_all(&[2; 100_000]).await.unwrap();
        browser.read_exact(&mut [0; 100_000]).await.unwrap();
        assert!(!carried.is_finished());

        browser.write_all(&[3; 5000]).await.unwrap();
        assert!(carried.await.unwrap());
        let mut rest = Vec::new();
        aws.read_to_end(&mut rest).await.unwrap();
        assert!(rest.is_empty());
    }

    #[tokio::test]
    async fn a_connection_that_ends_is_no_login() {
        let (mut browser, client) = tokio::io::duplex(1 << 10);
        let (mut aws, server) = tokio::io::duplex(1 << 10);
        let carried = tokio::spawn(carry(client, server));
        browser.write_all(b"question").await.unwrap();
        browser.shutdown().await.unwrap();
        let mut question = Vec::new();
        aws.read_to_end(&mut question).await.unwrap();
        aws.write_all(b"answer").await.unwrap();
        drop(aws);
        assert!(!carried.await.unwrap());
        let mut answer = Vec::new();
        browser.read_to_end(&mut answer).await.unwrap();
        assert_eq!(
            (&question[..], &answer[..]),
            (&b"question"[..], &b"answer"[..])
        );
    }
}
