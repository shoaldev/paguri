# Quickstart: First release

## 1. Keys, once (owner)

```sh
minisign -G -E -W -p assets/release/paguri.pub -s ~/paguri-release.key
gh secret set MINISIGN_SECRET_KEY < ~/paguri-release.key
```

Commit `assets/release/paguri.pub`. The certificate for macOS is the one of Coris (research R2; how it was made is in
its `specs/045-auto-update/quickstart.md`):

```sh
base64 -i ~/coris-cs.p12 | gh secret set MACOS_SIGNING_P12
gh secret set MACOS_SIGNING_PASSWORD        # the password of the .p12
```

Keep `paguri-release.key` in a password manager and delete the file.

## 2. The repository, once (owner)

1. Make it public (Settings › General). Read research R9 first.
2. Settings › Pages › Source: GitHub Actions.
3. Settings › Advanced Security › Private vulnerability reporting: on. `SECURITY.md` sends people there.

## 3. Without a release

```sh
cargo test -p paguri_service --test updates --test instance
cargo test -p paguri --test command
cargo run -p paguri_ui --example samples     # says that 99.0.0 is out; Options › General › Updates
cargo build --release -p paguri --target aarch64-apple-darwin
scripts/package-macos.sh aarch64-apple-darwin 0.0.0 /tmp/paguri-dist
```

## 4. The first alpha

```sh
scripts/release.sh 0.1.0-alpha.1
git push origin HEAD v0.1.0-alpha.1
```

Expected: the workflow ends with a published pre-release of six files. When it fails, the draft stays and nobody sees it.

## 5. On clean computers

| System | How | Expected |
|---|---|---|
| macOS | `curl -fsSL https://shoaldev.github.io/paguri/install.sh \| PAGURI_CHANNEL=preview sh` | opens without a warning |
| Ubuntu, Fedora | the same | in the launcher, with its icon; the tray where the desktop has one |
| Windows | the installer | SmartScreen warns; More info, Run anyway |
| each | sign in to AWS Single Sign-On with a personal account, start a session, `aws sts get-caller-identity` | works on the first try |
| each | the same with `credential-process-method` | works, also with a space in the name of the user |
| each | quit, `paguri erase --yes` (Windows: uninstall, Yes) | nothing of Paguri in the keychain, in its folder and in `~/.aws` |
