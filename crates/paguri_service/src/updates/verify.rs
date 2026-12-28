//! Whether a download is from the makers of Paguri (014, FR-003): their signature under the list of
//! files, made for this version, and the hash in it.

use std::fs::File;
use std::io;
use std::path::Path;

use minisign_verify::{PublicKey, Signature};
use sha2::{Digest as _, Sha256};

/// The hash of `file` in `list`, if the list can be trusted. `key` is the text of a `.pub` file of
/// minisign. Else one sentence that says why not.
pub fn hash_of(
    file: &str,
    list: &str,
    signature: &str,
    key: &str,
    version: &str,
) -> Result<String, &'static str> {
    const NOT_SIGNED: &str = "Its list of files is not signed with the key of Paguri.";
    let key = PublicKey::decode(key.trim()).map_err(|_| NOT_SIGNED)?;
    let signature = Signature::decode(signature).map_err(|_| NOT_SIGNED)?;
    let signed = key.verify(list.as_bytes(), &signature, false);
    signed.map_err(|_| NOT_SIGNED)?;
    // An older list, which is signed too, must not pass for this version.
    if signature.trusted_comment() != format!("paguri v{version}") {
        return Err("Its list of files is signed for another version.");
    }
    let mut lines = list.lines().filter_map(|line| line.split_once("  "));
    let found = lines.find(|(_, name)| *name == file);
    let (hash, _) = found.ok_or("Its list of files does not name the one for this computer.")?;
    Ok(hash.to_owned())
}

/// As in the list.
pub fn hash(file: &Path) -> io::Result<String> {
    let mut hasher = Sha256::new();
    io::copy(&mut File::open(file)?, &mut hasher)?;
    let hash = hasher.finalize();
    Ok(hash.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = include_str!("../../tests/fixtures/updates/test.pub");
    const LIST: &str = include_str!("../../tests/fixtures/updates/SHA256SUMS.txt");
    const SIGNATURE: &str = include_str!("../../tests/fixtures/updates/SHA256SUMS.txt.minisig");
    const BY_ANOTHER: &str = include_str!("../../tests/fixtures/updates/another-key.minisig");
    const FILE: &str = "paguri-0.2.0-linux-x86_64.tar.gz";

    #[test]
    fn only_the_signed_list_for_this_version_counts() {
        let listed = hash_of(FILE, LIST, SIGNATURE, KEY, "0.2.0").unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/updates");
        assert_eq!(hash(&fixtures.join(FILE)).unwrap(), listed);

        let changed = LIST.replacen(&listed[..1], "x", 1);
        for (file, list, signature, key, version, why) in [
            (FILE, LIST, BY_ANOTHER, KEY, "0.2.0", "not signed"),
            (FILE, &*changed, SIGNATURE, KEY, "0.2.0", "not signed"),
            (FILE, LIST, "", KEY, "0.2.0", "not signed"),
            (FILE, LIST, SIGNATURE, "UNSET", "0.2.0", "not signed"),
            (FILE, LIST, SIGNATURE, KEY, "0.3.0", "another version"),
            ("other", LIST, SIGNATURE, KEY, "0.2.0", "does not name"),
        ] {
            let said = hash_of(file, list, signature, key, version).unwrap_err();
            assert!(said.contains(why), "{said}");
        }
    }

    /// The first alpha, as it is on GitHub.
    #[test]
    fn a_published_release_can_be_trusted() {
        const LIST: &str = include_str!("../../tests/fixtures/updates/published.txt");
        const SIGNATURE: &str = include_str!("../../tests/fixtures/updates/published.minisig");
        let file = "paguri-0.1.0-alpha.1-macos-aarch64.zip";
        let hash = hash_of(file, LIST, SIGNATURE, super::super::KEY, "0.1.0-alpha.1");
        assert_eq!(hash.unwrap().len(), 64);
    }
}
