# Implementation Plan: AWS Single Sign-On from the command line

**Branch**: `feat/003-sso-login` | **Date**: 2026-12-24 | **Spec**: [spec.md](./spec.md)

## Summary

A new crate, `paguri_aws`, signs in, lists accounts and roles and gets keys. `paguri_service` keeps the sign-in in
the keychain, extends it, and hands keys to the sessions of 002 in place of the stand-in. A Cargo example drives it.

## Technical Context

**Language/Version**: Rust 1.100.1, edition 2024

**Primary Dependencies**: `aws-sdk-sso`, `aws-sdk-ssooidc` in `paguri_aws`; `keyring` 4.2, `serde_json` in
`paguri_service`; `open` 5.4 for the example only

**Storage**: the system keychain; integrations in `workspace.json`

**Testing**: `cargo test`; a stand-in for AWS in place of the HTTP client and a keychain in memory; Tokio's paused time

**Target Platform**: macOS, Windows, Linux

**Project Type**: desktop app; this feature is libraries and a developer command

**Performance Goals**: 200 accounts in under 30 seconds (SC-002)

**Constraints**: at most 5 requests at a time; no secret in an error, an event, `Debug` or `workspace.json`

**Scale/Scope**: hundreds of accounts, a few integrations

## Constitution Check

*Checked before research and again after design: no violation.*

| Principle | Holds? | How |
|---|---|---|
| I. Core crates without GPUI | yes | None names it. |
| II. Core logic is tested | yes | Every kind of failure has a test without a network (SC-003). |
| III. Secrets | yes | Keychain only; without one, signing in fails before the browser opens. `secrecy` types in between. |
| IV. AWS files | yes | Written by 002, unchanged. |
| V. Honest about itself | yes | Registers as `Paguri` and says so in the user agent. Requests go to AWS only. |
| VI. Works like Leapp | yes | The sign-in with a code. |
| VII. Libraries behind our types | yes | No SDK or `keyring` type in a public signature; the stand-in has its own. |
| VIII. Simplicity | yes | The one trait, `Keychain`, has two uses: the system's and the tests'. Commands for signing in come with the window that sends them (005). |

## Project Structure

### Documentation (this feature)

```text
specs/003-sso-login/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md, tasks.md
└── contracts/sso.md
```

### Source Code (repository root)

```text
crates/
├── paguri_core/src/integration.rs    # Integration and its rules
├── paguri_aws/
│   ├── src/lib.rs                    # Client, Error
│   ├── src/sign_in.rs                # register, code, wait, extend
│   ├── src/portal.rs                 # accounts and roles, keys, logout
│   ├── src/stand_in.rs               # answers instead of AWS (feature `stand-in`)
│   └── tests/{sign_in,portal}.rs
└── paguri_service/
    ├── src/keychain.rs               # the system's keychain, long values in parts
    ├── src/sso.rs                    # keeps, extends and ends sign-ins; the source of keys
    ├── examples/sso.rs               # the developer command
    └── tests/sso.rs                  # the user stories
```

**Structure Decision**: as in `docs/ARCHITECTURE.md`. STS waits for 007, which first needs it.

## Complexity Tracking

Nothing to justify.
