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
| `paguri` | Binary. Answers `paguri session generate` before any UI code (`--version` is not built yet); otherwise starts the app. | yes |

## Data flow

```mermaid
flowchart LR
  W[Window] -->|command| S[paguri_service]
  B[Background] -->|command| S
  C[A second copy] -->|local socket| S
  G[paguri session generate] -->|local socket| S
  S -->|event| B
  B --> W
  B --> T[Tray]
  B --> N[Notifications]
  S --> A[AWS]
  S --> K[Keychain]
  S --> F[AWS files]
```

The state has one owner, so the window and the tray cannot disagree. `Background` in `paguri_ui` lives as
long as the app and is the only one that hears events: closing destroys the window, since GPUI cannot hide
one on every system, and a new one gets what it has to know from there (008). The AWS SDK needs Tokio and GPUI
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
| Tray | `tray-icon` 0.29, no default features, `ksni` | The default on Linux needs GTK and libappindicator. It does not tell when nothing shows the icon: on Linux ask D-Bus, with the `zbus` 5 of `ksni`. Both only in `paguri_ui::tray` |
| Keychain | `keyring` 4.2 | macOS Keychain, Windows Credential Manager, Secret Service. Use `set_secret`: `set_password` takes twice the room on Windows |
| AWS | `aws-sdk-ssooidc` 1.128, `aws-sdk-sso` 1.126, `aws-sdk-sts` 1.135 | Need Rust 1.94.1. Without `aws-config`: nothing is read from the person's AWS files or variables. `aws-sdk-sts` comes with 012, for the response of a SAML login; 007 also uses it for `GetSessionToken` and `AssumeRole`, with the credentials given to the one request |
| Web console | `aws-smithy-http-client` 1.6, `aws-smithy-runtime-api` 1, `aws-smithy-types` 1 | Parts of the SDK, only in `paguri_aws`, for the one address of AWS that no SDK has ([010, research R4](../specs/010-session-tools/research.md)). The stand-in for AWS in tests, behind the Cargo feature `stand-in`, uses the last two as well |
| Async | `tokio` 1 | Only in `paguri_aws` and `paguri_service`; `paguri_ui` uses one of its channels. With `signal`: on macOS and Linux `SIGTERM`, `SIGINT` and `SIGHUP` stop every session, as Quit does |
| Local socket | `interprocess` 2.4 | Only in `paguri_service`. Between two copies of Paguri, and for `paguri session generate`: Unix socket; named pipe on Windows |
| Files | `tempfile` 3 | Atomic replace, readable only by the user from the start. The lock is the standard library's |
| Own entries | `sha2` 0.10 | Hashes of the lines written to the AWS files, and of a downloaded Paguri |
| New versions | `semver` 1, `minisign-verify` 0.3 | Only in `paguri_service::updates`, which also uses `sha2`. List and files come from GitHub with the parts of the SDK below "Web console" ([011, research R6](../specs/011-release/research.md)). The key is `assets/release/paguri.pub`. A copy of the program, `paguri update-helper`, replaces the app after it has ended, on macOS and Linux ([014](../specs/014-auto-update/research.md)) |
| Program for Windows | `winresource` 0.1 | Icon and version, only in the build script of `paguri` |
| Secrets in memory | `secrecy` 0.10 | Not printed by `Debug` |
| SAML login | an installed Chrome, Edge, Brave or Chromium with a profile of its own for each login address | A small client of our own in `paguri_service::browser`. The login is an ordinary window; the response is taken over a pipe from the same profile without a window ([012, research R1](../specs/012-iam-role-federated/research.md)). The window reaches the sign-in of AWS through a port of Paguri that only counts bytes, to notice the login (R13). On Windows `interprocess` makes the pipes |
| SAML response | `roxmltree` 0.21, `base64` 0.22, `form_urlencoded` 1 | Only in `paguri_aws` (012); `form_urlencoded` also for the web console (010) |
| Desktop | none: GPUI | Notifications, the clipboard and opening the browser. The service hands over the address, also that of the web console, which is as good as a password for 15 minutes and is not kept; `Background` opens it. macOS shows notifications only for an app bundle, so the window says the same. `open` 5.4 is only for the example of `paguri_service` |
| Time as text | `jiff` 1.1 | Local time in `paguri_ui`; in `paguri_core` the end of the keys that tools are given, in UTC |

The AWS files are edited by our own line editor in `paguri_core`: an INI library would lose the
comments, order and line endings of what the user wrote.

## Data

| Data | Kept in |
|---|---|
| SSO tokens and the OIDC client registration | Keychain, per integration |
| Long-term access keys of an IAM User | Keychain, per session |
| The login on the page of a company (SAML) | A browser profile for each login address, `saml/<number>` beside `workspace.json`, kept by the browser; never read by Paguri. Logging out deletes it |
| Keys obtained with an MFA code | Keychain, in the entry of the access keys, so the code is not asked for at each start |
| Keys of an active session | Memory, and the AWS credentials file with `credential-file-method`. With `credential-process-method` only memory: the AWS config file names the command that asks for them |
| Sessions, integrations (without whether the person is signed in: the keychain knows; with the profile, region and pin of each session that a logout removed), login addresses and whether a login worked last, profiles, segments, options, and which entries of the AWS files are ours | `workspace.json` in the user's configuration folder, on Windows the one that stays on the computer (`%LOCALAPPDATA%`); no secrets |
| Size and place of the window, whether the sidebar and the segments in it are shown, which columns are hidden, and whether the person knows that there is no tray | `window.json` in the same folder, written by the window |
| A newer Paguri until it is in place, and what the helper has to do | `update/` beside `workspace.json`; the unpacked app for a moment beside the old one |

- `workspace.json` has a version number. A file newer than the app is not opened or overwritten.
- Windows Credential Manager limits an entry to 2,560 bytes, so the keychain layer splits long values.
- One instance per user. It locks `instance.lock` beside `workspace.json` before it touches the AWS files; the
  system frees the lock however it ends. A second start asks the first over `paguri.sock` in the same folder
  (a named pipe on Windows) to show its window, and ends. `paguri session generate` asks for keys there; only
  the same user gets them. Each answer begins with the random number in `instance.proof`, which another
  program that took the name of the pipe cannot know.

## Site

`site/` holds the home page and the docs (`site/content/docs`): Fumadocs on TanStack Start, as in Coris, every
page rendered to HTML at build time, no server. `.github/workflows/pages.yml` builds it, adds
`assets/site/install.sh` and deploys both ([013](../specs/013-website/spec.md)). Its icons are those of
`crates/paguri_ui/assets`.

## Milestones

In the order they are built; the numbers only say when a spec was written. Risky things first, and
something usable as early as possible. SAML was to come before AWS Single Sign-On because the first users
log in that way (decided 2026-12-24), but 003, 005 and 006 were built by then; it comes next. Size: S, M, L.

| Spec | Result | Size | Needs |
|---|---|---|---|
| [`001-platform-spikes`](../specs/001-platform-spikes/spec.md) | GPUI, tray and keychain known to work on the three systems, or a way around | M | – |
| [`002-aws-files`](../specs/002-aws-files/spec.md) | Workspace, CI, session model, safe editing of the AWS files | L | – |
| [`004-main-window`](../specs/004-main-window/spec.md) | The window with the sessions table | L | 001, 002 |
| [`003-sso-login`](../specs/003-sso-login/spec.md) | Sign-in and keys from a developer command | M | 002 |
| [`005-integrations`](../specs/005-integrations/spec.md) | AWS Single Sign-On in the app | M | 003, 004 |
| [`006-named-profiles`](../specs/006-named-profiles/spec.md) | Profiles and Options | M | 004, 005 |
| [`012-iam-role-federated`](../specs/012-iam-role-federated/spec.md) | SAML login on the page of a company; add and edit such sessions. **First version for daily use** | L | 002, 004 |
| [`007-chained-iam-sessions`](../specs/007-chained-iam-sessions/spec.md) | IAM Role Chained, IAM User, MFA | L | 005, 012 |
| [`008-tray-background`](../specs/008-tray-background/spec.md) | Tray, notifications, sleep and quit | M | 001, 012 |
| [`010-session-tools`](../specs/010-session-tools/spec.md) | Web console, Copy, filters, segments, columns | M | 006 |
| [`009-credential-process`](../specs/009-credential-process/spec.md) | The second way to hand out keys | M | 006 |
| [`011-release`](../specs/011-release/spec.md) | Security review, installers | L | all |
| [`013-website`](../specs/013-website/spec.md) | Home page and docs on GitHub Pages | S | 011 |
| [`014-auto-update`](../specs/014-auto-update/spec.md) | New versions install themselves on macOS and Linux | M | 011 |

Built so far: 001 to 014. The first alpha, `v0.1.0-alpha.1`, came out on 2026-12-25.

## Test account

For SAML (012): a personal AWS account with an identity provider and a role, and a login page of one's
own, such as Keycloak on the same computer.

For AWS Single Sign-On (003, 005): a personal AWS account with AWS Organizations and an
[organization instance](https://docs.aws.amazon.com/singlesignon/latest/userguide/account-instances-identity-center.html)
of IAM Identity Center: an account instance cannot give access to AWS accounts. Never a company
account, unless the people who run it have agreed.
