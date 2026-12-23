# Implementation Plan: Sessions and safe AWS files

**Branch**: `feat/002-aws-files` | **Date**: 2026-12-23 | **Spec**: [spec.md](./spec.md)

## Summary

The Cargo workspace and its first two crates. `paguri_core` holds the rules: what a session is, when it
starts, renews and stops, an editor of the AWS files that touches only its own lines, and the workspace
file. `paguri_service` runs them: it owns the state, takes commands, asks for keys, writes, and sends
events. Keys come from a function given to the service, a stand-in until 003. There is no program to start
yet; tests show that it works.

## Technical Context

**Language/Version**: Rust 1.100.1 (`rust-toolchain.toml`), edition 2024

**Primary Dependencies**: `serde` 1, `serde_json` 1, `thiserror` 2, `secrecy` 0.10, `sha2` 0.10, `tempfile` 3
in `paguri_core`; `tokio` 1 in `paguri_service`. For tests: `proptest` 1. The file lock is the standard
library's (research R4–R6)

**Storage**: the AWS credentials and config files; `workspace.json`

**Testing**: `cargo test`; temporary folders and made-up keys, no network. Two tests start a second process
of themselves, to write at the same time and to be killed

**Target Platform**: macOS, Windows, Linux

**Project Type**: desktop app; this feature is its libraries

**Performance Goals**: none; the files are small

**Constraints**: every byte Paguri did not write stays; no secret in `workspace.json`, an error or an event;
no `unsafe`

**Scale/Scope**: hundreds of sessions, a handful active, AWS files of some hundred lines

## Constitution Check

*Checked before research and again after design: no violation.*

| Principle | Holds? | How |
|---|---|---|
| I. Core crates without GPUI | yes | Neither crate names it; CI does not install its Linux libraries. |
| II. Core logic is tested | yes | Each rule comes with its test; time and keys are passed in, so none waits or uses the network. |
| III. Secrets | yes | Keys are in `secrecy` types and in the credentials file only. The record of what was written holds hashes. Files left by a killed write are removed at the next start (R4). |
| IV. AWS files | yes | [contracts/aws-files.md](./contracts/aws-files.md); generated files show it (SC-001). |
| V. Honest about itself | yes | No request is made. |
| VI. Works like Leapp | yes | One session per profile. Asking before replacing is a difference the design already lists. |
| VII. Libraries behind our types | yes | `tempfile`, `sha2` and `serde_json` do not appear in a public signature. `secrecy` does: `CLAUDE.md` asks for its types. |
| VIII. Simplicity | yes | Two crates, both with work now. The source of keys is a function, not a trait. No logging, no program and no folder lookup until something needs them. |

## Project Structure

### Documentation (this feature)

```text
specs/002-aws-files/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── aws-files.md    # what is read, written, asked and left alone
│   ├── workspace.md    # workspace.json
│   └── service.md      # commands and events
└── tasks.md            # by /speckit-tasks
```

### Source Code (repository root)

```text
Cargo.toml                       # workspace, shared versions, lints (unsafe forbidden)
Cargo.lock
.github/workflows/ci.yml         # the gates on macOS, Windows and Linux (FR-014)
crates/
├── paguri_core/
│   ├── Cargo.toml
│   ├── src/
│   │   ├── lib.rs
│   │   ├── profile.rs           # ProfileName and its rules
│   │   ├── session.rs           # Session, its kind and state
│   │   ├── keys.rs              # Keys; when to renew, how long to pause
│   │   ├── aws_files.rs         # where they are, read–check–write, copies, clean-up
│   │   ├── aws_files/document.rs # the line editor: bytes in, bytes out, no file access
│   │   ├── file.rs              # lock and atomic replace, for the AWS files and the workspace
│   │   └── workspace.rs         # workspace.json
│   └── tests/
│       ├── round_trip.rs        # SC-001
│       └── processes.rs         # SC-002, SC-003
└── paguri_service/
    ├── Cargo.toml
    ├── src/
    │   ├── lib.rs               # Service, Command, Event
    │   └── sessions.rs          # start, renew, stop, retry
    └── tests/
        ├── sessions.rs          # the user stories
        └── secrets.rs           # SC-004
```

**Structure Decision**: two of the crates of `docs/ARCHITECTURE.md`. `paguri_service` comes now and not later
because stories 3 and 4 and FR-011 are about work over time, which `paguri_core` does not do. The package of
001 has a workspace of its own and stays out of this one.

## Complexity Tracking

Nothing to justify.
