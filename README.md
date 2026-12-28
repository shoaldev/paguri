<p align="center"><img src="assets/brand/paguri-app-icon.svg" width="96" alt=""></p>
<h1 align="center">Paguri</h1>

Paguri signs in to AWS and gives your tools temporary credentials: start a session, and the AWS CLI,
Terraform, sops or kustomize can use its named profile. It works like Leapp, is written in Rust on
[GPUI](https://github.com/zed-industries/gpui) through
[GPUI Kit](https://github.com/longbridge/gpui-kit), and belongs to the same family as
[Coris](https://github.com/shoaldev/coris).

**Status:** the window signs in to AWS Single Sign-On, lists every role as a session and starts it
under a named profile of your choice (002 to 006). For a company that signs in with SAML, add an IAM Role Federated session
(012): it needs Chrome, Edge, Brave or Chromium, and you log in in a small window of it, which then
closes by itself. IAM Role Chained assumes a role from another session, and IAM User keeps its access keys in
the keychain and asks for an MFA code (007). Closing the window leaves Paguri in the tray, where it keeps the keys fresh, also after a sleep or
without a network for a while, until you choose Quit (008). By default the keys are in the AWS credentials file;
with `credential-process-method`, in Options, no key is on disk and your tools ask Paguri for them each
time (009). A session also opens the AWS web console, and filters can be saved as segments (010). To look around without an AWS account, use
the made-up sessions below. The order of work is in
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#milestones).

The name comes from *Pagurus*, the hermit crab, which borrows a shell and moves to another.

## Install

Paguri is an alpha; read [their limits](SECURITY.md#known-limits-of-the-alpha) first.

- **macOS, Linux** (x86_64, glibc 2.39 or later: Ubuntu 24.04, Fedora 40):

  ```sh
  curl -fsSL https://shoaldev.github.io/paguri/install.sh | PAGURI_CHANNEL=preview sh
  ```

  Linux needs a Secret Service such as GNOME Keyring or KWallet.
- **Windows** 10 or later: `paguri-<version>-windows-x86_64-setup.exe` from the
  [releases](https://github.com/shoaldev/paguri/releases). SmartScreen warns; choose More info, then Run anyway.

On macOS and Linux Paguri then updates itself, and says so (014); Options › General › Updates turns that off. On
Windows it tells you of a new version. `v0.1.0-alpha.2` and older cannot do it yet: install the next version by hand.

The [docs](https://shoaldev.github.io/paguri/docs) say how to use it. [SECURITY.md](SECURITY.md) says what Paguri stores, what it sends, how to check a download and how to remove everything.

## First version

IAM Role Federated (SAML), AWS Single Sign-On, IAM Role Chained and IAM User with MFA; named profiles; the credentials file or
`credential_process`; the web console; a tray menu. macOS, Windows and Linux.

Not in it: Azure, GCP, LocalStack, SSM sessions, plugins, team
workspaces, importing from Leapp, and the AWS China and GovCloud partitions.

## Working on it

Rust comes from [rust-toolchain.toml](rust-toolchain.toml) through [rustup](https://rustup.rs). Linux also needs
the libraries that [CI](.github/workflows/ci.yml) installs.

```sh
cargo build --workspace
cargo test --workspace
cargo run -p paguri_ui --example samples   # the window and the tray with made-up sessions
```

- [CLAUDE.md](CLAUDE.md): how coding agents work here
- [CONTRIBUTING.md](CONTRIBUTING.md): commits and branches; run `git config core.hooksPath .githooks` once
- [Constitution](.specify/memory/constitution.md): the rules every change keeps
- [Specs](specs/): one folder per milestone, made with [Spec Kit](https://github.com/github/spec-kit)
- Design: the folder `paguri/` of `shoaldev/shoal-design`, as a sibling checkout

## License

[Apache-2.0](LICENSE). AWS is a trademark of Amazon.com, Inc. or its affiliates. Paguri is not
affiliated with Amazon or with Leapp.
