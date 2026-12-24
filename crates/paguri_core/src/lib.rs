//! The rules of Paguri: sessions, integrations, profiles, keys, the workspace file and the AWS files.
//! No network, no keychain, no interface.

pub mod address;
pub mod aws_files;
pub mod file;
pub mod integration;
pub mod keys;
pub mod layout;
pub mod list;
pub mod profile;
pub mod session;
pub mod workspace;

use std::io;
use std::path::{Path, PathBuf};

pub type Result<T> = std::result::Result<T, Error>;

/// What can go wrong. No variant holds a key, a token or the text of a file.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    WrongInput(&'static str),
    #[error("{path} cannot be read: {kind}")]
    NotReadable { path: PathBuf, kind: io::ErrorKind },
    #[error("{path} cannot be written: {kind}")]
    NotWritable { path: PathBuf, kind: io::ErrorKind },
    #[error("{path} is in use by another program")]
    InUse { path: PathBuf },
    #[error("{path}, line {line}: {problem}. The file was not changed")]
    NotUnderstood {
        path: PathBuf,
        line: usize,
        problem: &'static str,
    },
    #[error(
        "AWS tools cannot read the path of Paguri. Move it to a folder with letters, digits and \
         spaces only"
    )]
    PathNotUsable,
    #[error("Sessions use this address: {}", sessions.join(", "))]
    AddressInUse { sessions: Vec<String> },
    #[error("{path} was written by a newer version of Paguri")]
    NewerWorkspace { path: PathBuf },
}

impl Error {
    fn not_readable(path: &Path, error: &io::Error) -> Self {
        Self::NotReadable {
            path: path.into(),
            kind: error.kind(),
        }
    }

    fn not_writable(path: &Path, error: &io::Error) -> Self {
        Self::NotWritable {
            path: path.into(),
            kind: error.kind(),
        }
    }
}
