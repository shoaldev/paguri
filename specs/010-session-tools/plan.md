# Implementation Plan: Session tools

**Branch**: `feat/010-session-tools` | **Date**: 2026-12-25 | **Spec**: [spec.md](./spec.md)

## Summary

The service gets an address for the web console with the keys of a session, active or not, and hands it to `Background`, which opens or copies it. Filters are a rule in `paguri_core::list`; segments are kept in the workspace, hidden columns with the layout of the window.

## Technical Context

**Language/Version**: Rust 1.100.1, edition 2024

**Primary Dependencies**: `aws-smithy-http-client` 1.6 is new as a direct dependency, and compiled already by the SDK; `aws-smithy-runtime-api`, `aws-smithy-types` and `serde_json` are no longer only for tests in `paguri_aws` (research R4)

**Storage**: `workspace.json` gets segments and the length of a console session, `window.json` the hidden columns

**Testing**: `cargo test`; the stand-in for AWS, paused time, window tests

**Target Platform**: macOS, Windows, Linux

**Project Type**: desktop app

**Performance Goals**: the console opens within three seconds (SC-001)

**Constraints**: the address is a secret for 15 minutes

**Scale/Scope**: hundreds of sessions, tens of segments

## Constitution Check

*Checked before research and again after design: one exception, below.*

| Principle | Holds? | How |
|---|---|---|
| I. Core crates without GPUI | exception | Rules in core, calls in `paguri_aws`, state in the service. The address of the console passes through `Background`. |
| II. Core logic is tested | yes | Every task brings its tests. |
| III. Secrets | yes | Keys go to AWS in a body. The address is wrapped, never logged, kept nowhere; it is on the clipboard only when the person puts it there, with a warning. |
| IV. AWS files | yes | Not touched. |
| V. Honest about itself | yes | `signin.aws.amazon.com` is AWS; the request says Paguri. |
| VI. Works like Leapp | yes | By the design; the comparison is still open (spec, Clarifications). No Role Arn for Single Sign-On (R6). |
| VII. Libraries behind our types | yes | `paguri_aws` gives a `SecretString`. |
| VIII. Simplicity | yes | No new crate of ours, no trait. |

## Project Structure

```text
crates/
├── paguri_core/src/list.rs, session.rs, workspace.rs, layout.rs
├── paguri_aws/src/console.rs (new), lib.rs, stand_in.rs, tests/console.rs (new)
├── paguri_service/src/console.rs (new), lib.rs, sessions.rs, addresses.rs, integrations.rs, forms.rs, iam.rs
│   └── tests/iam.rs, common/mod.rs   # every kind of session is there
└── paguri_ui/src/filters.rs (new), table.rs, sidebar.rs, title_bar.rs, action_bar.rs, options.rs, window.rs, background.rs, messages.rs
```

**Structure Decision**: the crates of `docs/ARCHITECTURE.md`, which changes with the code: the new direct dependency, what is kept where, what is built.

## Order and risks

Core, AWS, service, then the window story by story.

| Risk | What then |
|---|---|
| `POST` or a length that AWS refuses in another way than read | the table "First" of the quickstart, before this is called done |
| The design guessed what Leapp has | labels and entries are in one place each |

## Complexity Tracking

| Violation | Why needed | Simpler alternative rejected because |
|---|---|---|
| I: `Background` holds a secret, the address of the console, for the moment of one call | only GPUI opens the browser and has the clipboard | two more dependencies in the service, for each of three systems (R5) |
