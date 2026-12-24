# Architecture

Paguri is a desktop app that signs in to AWS and hands out temporary credentials to other programs.
Rules that every change must keep are in
[`.specify/memory/constitution.md`](../.specify/memory/constitution.md).

## Crates

```
paguri ──► paguri_ui ──► paguri_service ──► paguri_aws ──► paguri_core
```

| Crate | Responsibility | GPUI |
|---|---|---|
| `paguri_core` | Sessions, integrations, profiles and their states; when to renew; the workspace file; the editor of the AWS files. No network, no keychain. | no |
| `paguri_aws` | Calls to AWS: SSO sign-in, accounts and roles, STS, the web console address. Maps AWS errors to our own. | no |
| `paguri_service` | Owns the state. Takes commands, runs the work, sends events. Holds the keychain, wake-up detection and the local socket. | no |
| `paguri_ui` | Window, tray and system notifications. | yes |
| `paguri` | Binary. Answers `paguri session generate` and `--version` before any UI code; otherwise starts the app. | yes |

## Data flow

```mermaid
flowchart LR
  W[Window] -->|command| S[paguri_service]
  T[Tray] -->|command| S
  G[paguri session generate] -->|local socket| S
  S -->|event| W
  S -->|event| T
  S --> A[AWS]
  S --> K[Keychain]
  S --> F[AWS files]
```

The state has one owner, so the window and the tray cannot disagree. The AWS SDK needs Tokio and GPUI
has its own executor: `paguri_service` runs Tokio on its own thread, and channels join the two.

## Dependencies

Chosen on 2026-12-23. Cargo resolves the set together, and on Linux it brings in no GTK. The UI, tray,
keychain and Tokio have run on macOS and Linux, **not yet on Windows**; the AWS SDK for signing in (003)
on macOS. The rest has not been compiled. See the [results of 001](../specs/001-platform-spikes/spike/results.md). Each is added by the
milestone that first uses it.

| Area | Crate | Notes |
|---|---|---|
| UI | `gpui-kit` 0.13 | The same as Coris. Pins and re-exports GPUI and gpui-component. 1.1 exists; moving to it is decided together with Coris |
| Fonts | Inter, JetBrains Mono | In the program (`crates/paguri_ui/assets`), under the SIL OFL 1.1 |
| Tray | `tray-icon` 0.29, no default features, `ksni` | The default on Linux needs GTK and libappindicator. It does not tell when nothing shows the icon: on Linux ask D-Bus, with the `zbus` 5 of `ksni` |
| Keychain | `keyring` 4.2 | macOS Keychain, Windows Credential Manager, Secret Service. Use `set_secret`: `set_password` takes twice the room on Windows |
| AWS | `aws-sdk-ssooidc` 1.128, `aws-sdk-sso` 1.126, `aws-sdk-sts` 1.134 | Need Rust 1.94.1. Without `aws-config`: nothing is read from the person's AWS files or variables. `aws-sdk-sts` comes with 007 |
| Tests against AWS | `aws-smithy-runtime-api` 1, `aws-smithy-types` 1 | Only for the stand-in for AWS in `paguri_aws`, behind the Cargo feature `stand-in` |
| Async | `tokio` 1 | Only in `paguri_aws` and `paguri_service` |
| Local socket | `interprocess` 2.4 | Unix socket; named pipe on Windows |
| Files | `tempfile` 3 | Atomic replace, readable only by the user from the start. The lock is the standard library's |
| Own entries | `sha2` 0.10 | Hashes of the lines written to the AWS files |
| Secrets in memory | `secrecy` 0.10 | Not printed by `Debug` |
| Desktop | none: GPUI | Notifications and opening the browser. The service hands over the address, the window opens it. macOS shows notifications only for an app bundle, so the window says the same. `open` 5.4 is only for the example of `paguri_service` |
| Local time | `jiff` 1.1 | Only in `paguri_ui` |

The AWS files are edited by our own line editor in `paguri_core`: an INI library would lose the
comments, order and line endings of what the user wrote.

## Data

| Data | Kept in |
|---|---|
| SSO tokens and the OIDC client registration | Keychain, per integration |
| Long-term access keys of an IAM User | Keychain, per session |
| Keys obtained with an MFA code | Keychain, so the code is not asked for at each start |
| Keys of an active session | Memory, and the AWS credentials file with `credential-file-method` |
| Sessions, integrations (without whether the person is signed in: the keychain knows; with the profile, region and pin of each session that a logout removed), profiles, segments, options, and which entries of the AWS files are ours | `workspace.json` in the user's configuration folder; no secrets |
| Size and place of the window, and whether the sidebar is shown | `window.json` in the same folder, written by the window |

- `workspace.json` has a version number. A file newer than the app is not opened or overwritten.
- Windows Credential Manager limits an entry to 2,560 bytes, so the keychain layer splits long values.
- One instance per user. A second start shows the window of the first.

## Milestones

Risky things first, and something usable as early as possible. Size: S, M, L.

| Spec | Result | Size | Needs |
|---|---|---|---|
| [`001-platform-spikes`](../specs/001-platform-spikes/spec.md) | GPUI, tray and keychain known to work on the three systems, or a way around | M | – |
| [`002-aws-files`](../specs/002-aws-files/spec.md) | Workspace, CI, session model, safe editing of the AWS files | L | – |
| [`003-sso-login`](../specs/003-sso-login/spec.md) | Sign-in and keys from a developer command | M | 002 |
| [`004-main-window`](../specs/004-main-window/spec.md) | The window with the sessions table | L | 001, 002 |
| [`005-integrations`](../specs/005-integrations/spec.md) | **First version for daily use** | M | 003, 004 |
| [`006-named-profiles`](../specs/006-named-profiles/spec.md) | Profiles and Options | M | 005 |
| [`007-chained-iam-sessions`](../specs/007-chained-iam-sessions/spec.md) | IAM Role Chained, IAM User, MFA | L | 005 |
| [`008-tray-background`](../specs/008-tray-background/spec.md) | Tray, notifications, sleep and quit | M | 001, 005 |
| [`009-credential-process`](../specs/009-credential-process/spec.md) | The second way to hand out keys | M | 006 |
| [`010-session-tools`](../specs/010-session-tools/spec.md) | Web console, Copy, filters, segments, columns | M | 006 |
| [`011-release`](../specs/011-release/spec.md) | Security review, installers | L | all |

003 and 004 can be built side by side; so can 006, 007 and 008.

## Test account

A personal AWS account with AWS Organizations and an
[organization instance](https://docs.aws.amazon.com/singlesignon/latest/userguide/account-instances-identity-center.html)
of IAM Identity Center: an account instance cannot give access to AWS accounts. Never a company
account, unless the people who run it have agreed.
