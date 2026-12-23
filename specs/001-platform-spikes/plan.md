# Implementation Plan: Platform spikes

**Branch**: `chore/001-platform-spikes` | **Date**: 2026-12-23 | **Spec**: [spec.md](./spec.md)

## Summary

Three small programs answer the three questions of the spec on each desktop: a window with a table, a
form and a dialog; a tray beside a window; a keychain with long values. The results go into
`spike/results.md` and, where they change a choice, into `docs/ARCHITECTURE.md`. The code is not kept
for the app.

## Technical Context

**Language/Version**: Rust 1.100.1 (`rust-toolchain.toml`), edition 2024

**Primary Dependencies**: `gpui-kit` 0.13, `tray-icon` 0.29 with `ksni`, `keyring` 4.2, `tokio` 1 (research R1–R4)

**Storage**: the system keychain, with test values only

**Testing**: by hand, on each desktop, following `quickstart.md`

**Target Platform**: macOS, Windows 11, Linux with GNOME and with KDE

**Project Type**: throw-away programs, in a Cargo package outside the app's workspace

**Performance Goals**: none; memory and start time are written down as a baseline

**Constraints**: no AWS, no real secrets

**Scale/Scope**: about 200 rows, one menu, one value of 8 KB

## Constitution Check

| Principle | Holds? | How |
|---|---|---|
| I. Core crates without GPUI | yes | No core crate is touched. |
| II. Core logic is tested | does not apply | No core behavior is added; the code is thrown away. |
| III. Secrets | yes | Test values only. |
| IV. AWS files | yes | Not touched. |
| V. Honest about itself | yes | No request is made. |
| VI. Works like Leapp | yes | Nothing is copied. |
| VII. Libraries behind our types | does not apply | No public API. |
| VIII. Simplicity | yes | One package, three programs, no shared code. |

## Project Structure

### Documentation (this feature)

```text
specs/001-platform-spikes/
├── spec.md
├── plan.md
├── research.md
├── quickstart.md
└── tasks.md
```

### Source Code (repository root)

```text
specs/001-platform-spikes/spike/
├── Cargo.toml          # its own [workspace], so the app's never sees it
├── src/bin/window.rs
├── src/bin/tray.rs
├── src/bin/keychain.rs
└── results.md          # one table per question, one column per desktop
```

**Structure Decision**: the code lives beside the spec, as the spike of Coris' `045` does, because it
documents an answer and is not part of the app.
