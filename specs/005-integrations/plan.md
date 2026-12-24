# Implementation Plan: AWS Single Sign-On in the app

**Branch**: `feat/005-integrations` | **Date**: 2026-12-24 | **Spec**: [spec.md](./spec.md)

## Summary

The service learns to log in, sync, log out and notice the end of a login, with the `Sso` of 003. What a sync does to
the sessions is decided in `paguri_core`, in one change that is saved as a whole. The window gets the form, the login
window, the menu of an integration, and messages and system notifications about logins.

## Technical Context

**Language/Version**: Rust 1.100.1, edition 2024

**Primary Dependencies**: those of 003 and 004. New: `jiff` 1.1 in `paguri_ui`, in `Cargo.lock` already (R11). The
notifications are GPUI's; `notify-rust` is not added (R10)

**Storage**: `workspace.json`, with what a logout remembers; logins in the keychain, as in 003

**Testing**: `cargo test`; rules in `paguri_core`, the service with the stand-in for AWS and a clock that the test moves,
the window without a display

**Target Platform**: macOS, Windows, Linux. Neither window nor notifications have run on Windows yet

**Project Type**: desktop app

**Performance Goals**: from the empty app to a working AWS command in under three minutes (SC-001); 200 accounts in
under 30 seconds (003)

**Constraints**: the window never waits for AWS or the keychain; a failed sync changes nothing; no browser page opens
unless the person did something

**Scale/Scope**: a few integrations; hundreds of accounts and roles

## Constitution Check

*Checked before research and again after design: no violation.*

| Principle | Holds? | How |
|---|---|---|
| I. Core crates without GPUI | yes | The service says that a login ends; `paguri_ui` shows it. The window opens an address and sends commands. |
| II. Core logic is tested | yes | Sync, remembering, logins, their end, logout and delete each come with tests. The stand-in answers for AWS. |
| III. Secrets | yes | Logins only in the keychain. A finished login passes through the service in `secrecy` types until it is kept (R2). Delete keeps the integration if its login cannot be removed (R8). |
| IV. AWS files | yes | Sessions stop through 002, which removes only what Paguri wrote. |
| V. Honest about itself | yes | Requests go to AWS only. The browser opens the address that AWS gave. |
| VI. Works like Leapp | yes | Sync, Logout and Delete do what its documentation says. Where it is silent, the design decides (R4, R9). |
| VII. Libraries behind our types | yes | `AccountRole` is ours and moves to `paguri_core`. No type of `jiff` or GPUI leaves `paguri_ui`. |
| VIII. Simplicity | yes | No new crate or trait. One new dependency, used in the same change, and one that the architecture named is dropped. |

## Project Structure

### Documentation (this feature)

```text
specs/005-integrations/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md
├── contracts/service.md     # commands, snapshot, events, Sso
├── contracts/window.md      # form, login window, menu, messages, notifications
└── tasks.md                 # by /speckit-tasks
```

### Source Code (repository root)

```text
docs/ARCHITECTURE.md               # notifications by GPUI, jiff, what is in workspace.json
crates/
├── paguri_core/src/
│   ├── integration.rs             # AccountRole, remembered sessions, the list of regions
│   └── workspace.rs               # sync, log out, delete, rename
├── paguri_aws/src/portal.rs       # uses AccountRole of paguri_core
├── paguri_service/
│   ├── src/
│   │   ├── lib.rs                 # commands, events, snapshot
│   │   ├── integrations.rs        # new: login, queue, sync, logout, the end of a login
│   │   ├── sessions.rs            # a start that waits for a login
│   │   └── sso.rs                 # sign in without an integration, keep, login, extend
│   ├── tests/integrations.rs      # new: the user stories
│   └── examples/sso.rs            # follows the new commands
├── paguri_ui/
│   ├── assets/icons/              # edit, sign-out, info
│   ├── src/
│   │   ├── integration_form.rs    # new: form and login window
│   │   ├── notifications.rs       # new: system notifications and their buttons
│   │   ├── messages.rs            # about integrations; a button in a message
│   │   ├── sidebar.rs             # state and menu of an integration
│   │   ├── title_bar.rs           # Sync
│   │   ├── window.rs, lib.rs      # snapshot, commands, the identity of the app
│   │   └── tests.rs
│   └── examples/samples.rs        # with the stand-in for AWS
└── paguri/src/main.rs             # hands Sso to the service
```

**Structure Decision**: the crates of `docs/ARCHITECTURE.md`. That document changes in the same change: `notify-rust`
goes, `jiff` comes, and notifications move from the service to `paguri_ui`, because GPUI shows them.

## Order and risks

1. **Notifications first**: a bundle made by hand on macOS shows one with a button, or does not (R10). The feature works
   either way, but the answer decides what a week of daily use (SC-002) can test.
2. `paguri_core`: sync, remember, delete, rename.
3. `Sso`, then the service: add and sync (stories 1 and 2), the end of a login (story 3), logout and delete (story 4).
4. The window in the same order, then the samples.
5. By eye against the design, and by hand with the test account ([quickstart.md](./quickstart.md)).

| Risk | What then |
|---|---|
| Whether AWS lets this login be extended is not known (003, SC-004) | both ways are built and tested (R6) |
| 004 has not been built on Windows or Linux in CI | push 004 and see it pass before the window work here |
| A sync changes many sessions at once | saved as a whole; stops only what is gone; tested with a failure at each step |

## Complexity Tracking

Nothing to justify.
