# Implementation Plan: Tray and running in the background

**Branch**: `feat/008-tray-background` | **Date**: 2026-12-24 | **Spec**: [spec.md](./spec.md)

## Summary

The app outlives its window. One listener in `paguri_ui` hears the service for as long as the app runs; it feeds a system tray, sends the notifications and opens the window when only the person can go on. The
service learns to get through sleep and a lost network without stopping sessions, says an outage once, and removes its entries also when Linux ends it. A second start shows the window of the first.

## Technical Context

**Language/Version**: Rust 1.100.1, edition 2024

**Primary Dependencies**: new: `tray-icon` 0.29 (no default features, `ksni`), on Linux `zbus` 5, both only in `paguri_ui`. `interprocess` 2.4, until now only on Windows, on all systems. `tokio` with the feature `signal`. All named in `docs/ARCHITECTURE.md`

**Storage**: `window.json` gets one field; `instance.lock` and, on macOS and Linux, `paguri.sock` beside `workspace.json`

**Testing**: `cargo test`; paused time and the stand-in for AWS, window tests without a display, second processes for one copy and `SIGTERM`

**Target Platform**: macOS, Windows, Linux with and without a tray

**Project Type**: desktop app

**Performance Goals**: new keys within a minute of waking with a network (SC-001); 24 hours without growth (SC-002)

**Constraints**: `unsafe` is forbidden, so only what the libraries offer safely; Windows gives about 5 seconds at shutdown

**Scale/Scope**: tens of entries in the menu; one user, one copy

## Constitution Check

*Checked before research and again after design: no violation.*

| Principle | Holds? | How |
|---|---|---|
| I. Core crates without GPUI | yes | Waking, outages, signals and the single copy are in `paguri_service`. Tray and `Background` render snapshots and send commands. |
| II. Core logic is tested | yes | Menu order in `paguri_core`; sleep, outage and clock with paused time; one copy and `SIGTERM` with processes. Tray, waking and D-Bus are thin and checked by hand (research R10). |
| III. Secrets | yes | Entries go at quit, log out and shutdown; else at the next start. The socket carries one word. Notifications hold names only. |
| IV. AWS files | yes | Written through 002, unchanged. A second copy no longer removes the entries of the first (research R8). |
| V. Honest about itself | yes | The new check sends an empty request to STS, with nothing about the person. |
| VI. Works like Leapp | yes | The menu follows the design. |
| VII. Libraries behind our types | yes | `tray-icon` and `zbus` only in `paguri_ui::tray`, `interprocess` only in `paguri_service`. |
| VIII. Simplicity | yes | No new crate or trait. Every dependency is used in this change. |

## Project Structure

### Documentation (this feature)

```text
specs/008-tray-background/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md
├── contracts/service.md, contracts/window.md
└── tasks.md                           # by /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── paguri_core/src/
│   ├── list.rs                     # the two groups of the menu
│   ├── keys.rs                     # pauses without a network
│   └── layout.rs                   # told_no_tray
├── paguri_aws/src/lib.rs, stand_in.rs   # reachable
├── paguri_service/
│   ├── src/sessions.rs             # waking, the minute after it, no end without a network
│   ├── src/outage.rs               # new: said once
│   ├── src/instance.rs             # new: the lock and the socket
│   ├── src/saml.rs                 # asks for the network before the browser
│   ├── src/integrations.rs, addresses.rs, codes.rs   # what a login stopped
│   ├── src/lib.rs                  # commands, events, signals, ending
│   └── tests/sessions.rs, federated.rs, integrations.rs, iam.rs, instance.rs (new)
├── paguri_ui/
│   ├── src/background.rs           # new: the listener, opening the window, missed messages
│   ├── src/tray.rs                 # new: entries, icon, whether one is shown
│   ├── src/notifications.rs        # grouped; answers without a window
│   ├── src/lib.rs, window.rs, title_bar.rs, integration_form.rs, messages.rs, assets.rs, tests.rs
│   ├── assets/tray/                # new: three drawings
│   └── examples/samples.rs
└── paguri/src/main.rs              # one copy, before the service starts
```

**Structure Decision**: the crates of `docs/ARCHITECTURE.md`. That document changes with the code: `Background` in the data flow, the two new files, `signal`, where `interprocess` is used, what is built so far.
Changed with the code as well: FR-011 and the states in 002, the message "no network, renewing" in 004.

## Order and risks

1. The table "First" of the [quickstart](./quickstart.md), with a throw-away build, on the systems at hand.
2. Story 3 and 4 in the service: they need no tray and help at once.
3. One copy.
4. `Background`, with the window still quitting the app: every window test passes before anything new is added.
5. Story 1 and 2: tray, closing, notifications.
6. By hand, the 24 hours last.

| Risk | What then |
|---|---|
| Windows has never been run by hand (001) | everything for it is by reading; the milestone is not done there until someone went through the quickstart |
| The icon in color cannot be seen on a light taskbar (research R2) | a question for the design; the shape stays |
| App Nap delays more than a minute | switched off in the bundle by 011; the signal of waking stays |
| Moving the listener out of the window breaks dialogs that depend on the order of events | a step of its own, with the 2,274 lines of window tests as they are, only the harness adapted |
| On Linux the display goes before `SIGTERM` comes | the next start cleans up; written into the results |

## Complexity Tracking

Nothing to justify.
