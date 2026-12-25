# Implementation Plan: First release

**Branch**: `build/011-release` | **Date**: 2026-12-25 | **Spec**: [spec.md](./spec.md)

## Summary

The release workflow of Coris, with Windows. The app tells once of a newer version, can erase what it keeps, and says its version. The findings of a review are fixed, and `SECURITY.md` says what a company has to know.

## Technical Context

**Language/Version**: Rust 1.100.1, edition 2024; shell and Inno Setup for the packages

**Primary Dependencies**: `semver` 1 (compiled already), only in `paguri_service`; `winresource` 0.1, only to build for Windows

**Storage**: two fields in `workspace.json`; `instance.proof` beside it

**Testing**: `cargo test`; the packages are installed by the workflow that makes them

**Target Platform**: macOS 11 and later (both processors), Windows 10 x64, Linux x86_64 with glibc 2.39

**Project Type**: desktop app

**Constraints**: nothing is sent but the request (FR-004); nothing is published that was not checked

## Constitution Check

*Checked before research and again after design: no exception.*

| Principle | Holds? | How |
|---|---|---|
| I. Core crates without GPUI | yes | The check and the erasing are in the service. |
| II. Core logic is tested | yes | Every task brings its tests; GitHub is a stand-in. |
| III. Secrets | yes | `erase` removes them; copies of the AWS files no longer hold ours. The signing keys are only secrets of the workflow. |
| IV. AWS files | yes | `erase` takes out only what is recorded as ours. |
| V. Honest about itself | yes | The request says Paguri; the page says what is not signed and not reviewed. |
| VI. Works like Leapp | yes | It also tells of new versions. |
| VII. Libraries behind our types | yes | `semver::Version` is in the service and its events; it is a value, and `paguri_ui` only prints it. |
| VIII. Simplicity | yes | No new crate of ours, no updater. |

## Project Structure

```text
.github/workflows/  release.yml, cache-release.yml, maintain-rust-cache.yml, pages.yml (new), ci.yml
assets/             site/install.sh, linux/, windows/, release/paguri.pub (new)
scripts/            release.sh, package-macos.sh, check-install.sh, verify-release.sh (new)
cliff.toml, deny.toml, SECURITY.md (new)
crates/
├── paguri/src/main.rs, build.rs (new)
├── paguri_core/src/workspace.rs, aws_files.rs
├── paguri_aws/src/releases.rs (new)
├── paguri_service/src/updates.rs, erase.rs (new), instance.rs, browser.rs
└── paguri_ui/src/options.rs, messages.rs, window.rs, assets.rs
```

## Risks

| Risk | What then |
|---|---|
| The workflow has never run: the installer and the containers are only read, not tried | the first tag shows it; a failure leaves a draft |
| `api.github.com` refuses an address with many people behind it (60 requests an hour) | silent, asked again after an hour |
