//! US3: does the system keychain keep a value as long as an AWS token?
//!
//! `keychain` stores 8 KB, `keychain read` compares it, `keychain delete` removes it. Each is a
//! process of its own, so `read` also shows that the value outlives the one that stored it.

use std::process::ExitCode;
use std::time::Instant;

use keyring::v1::{Entry, Error, Result};

const SERVICE: &str = "dev.coris.paguri.spike";
const LENGTH: usize = 8 * 1024;
/// Windows Credential Manager takes 2,560 bytes an entry (`CRED_MAX_CREDENTIAL_BLOB_SIZE`).
const PART: usize = if cfg!(windows) { 2560 } else { LENGTH };

/// Not a secret: a pattern that shows a part that is missing or out of order.
fn test_value() -> Vec<u8> {
    (0..LENGTH).map(|i| b'!' + (i * 7 % 89) as u8).collect()
}

fn part(index: usize) -> Result<Entry> {
    Entry::new(SERVICE, &format!("test.{index}"))
}

fn store() -> Result<String> {
    let value = test_value();
    for (index, bytes) in value.chunks(PART).enumerate() {
        part(index)?.set_secret(bytes)?;
    }
    let parts = value.len().div_ceil(PART);
    Ok(format!("stored {LENGTH} bytes in {parts} part(s)"))
}

fn read() -> Result<String> {
    let mut value = Vec::new();
    for index in 0..LENGTH.div_ceil(PART) {
        value.extend(part(index)?.get_secret()?);
    }
    let same = if value == test_value() {
        "the same"
    } else {
        "DIFFERENT"
    };
    Ok(format!("read {} bytes: {same}", value.len()))
}

fn delete() -> Result<String> {
    for index in 0..LENGTH.div_ceil(PART) {
        part(index)?.delete_credential()?;
    }
    match part(0)?.get_secret() {
        Err(Error::NoEntry) => Ok("deleted".into()),
        Ok(_) => Ok("STILL THERE after delete".into()),
        Err(error) => Err(error),
    }
}

fn main() -> ExitCode {
    let start = Instant::now();
    if let Err(error) = Entry::store_status() {
        println!("no keychain: {error} ({error:?})");
        return ExitCode::FAILURE;
    }
    let result = match std::env::args().nth(1).as_deref() {
        None | Some("store") => store(),
        Some("read") => read(),
        Some("delete") => delete(),
        Some(other) => {
            println!("unknown command {other}: store, read or delete");
            return ExitCode::FAILURE;
        }
    };
    let took = start.elapsed();
    match result {
        Ok(text) => {
            println!("{text} ({took:.1?})");
            ExitCode::SUCCESS
        }
        Err(error) => {
            println!("error after {took:.1?}: {error} ({error:?})");
            ExitCode::FAILURE
        }
    }
}
