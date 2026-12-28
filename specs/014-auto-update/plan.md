# Implementation Plan: Automatic updates

**Branch**: `feat/014-auto-update` | **Date**: 2026-12-28 | **Spec**: [spec.md](./spec.md)

## Summary

The check of 011 goes on to download, verify and replace, the way Coris does, on macOS and Linux.

## Technical Context

**Language/Version**: Rust 1.100.1, edition 2024

**Primary Dependencies**: `minisign-verify` 0.3 (new), `sha2` 0.10, both in `paguri_service::updates`

**Storage**: two fields in `workspace.json`; the folder `update/`

**Testing**: `cargo test`; GitHub is a stand-in, a test key signs, small scripts are the app

**Target Platform**: macOS and Linux; Windows as before

## Constitution Check

| Principle | Holds? | How |
|---|---|---|
| I. Core crates without GPUI | yes | All of it is in the service; the window shows a stage and sends commands. |
| II. Core logic is tested | yes | Every task brings its tests. |
| III. Secrets | yes | None are involved. Sessions stop first, so no key stays in a file. |
| IV. AWS files | yes | Not touched; the path in the AWS config file stays right. |
| V. Honest about itself | yes | Only GitHub, as before; `SECURITY.md` says what comes from there. |
| VI. Works like Leapp | yes | Leapp updates itself too. |
| VII. Libraries behind our types | yes | `minisign-verify` stays in `updates::verify`. |
| VIII. Simplicity | yes | No new crate of ours; one new dependency, used here. |

## Project Structure

```text
crates/
├── paguri/src/main.rs
├── paguri_core/src/workspace.rs
├── paguri_aws/src/releases.rs, stand_in.rs
├── paguri_service/src/updates.rs, updates/install.rs, updates/verify.rs (new), lib.rs, sessions.rs
└── paguri_ui/src/options.rs, messages.rs, window.rs, background.rs, lib.rs
```

## Risks

| Risk | What then |
|---|---|
| It has never replaced a published version | quickstart 2, with two real releases, before people are told of it |
| macOS refuses the rename | the person is told what to allow (research R5) |
