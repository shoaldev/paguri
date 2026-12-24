# Implementation Plan: Named profiles and Options

**Branch**: `feat/006-named-profiles` | **Date**: 2026-12-24 | **Spec**: [spec.md](./spec.md)

## Summary

002 built the rules: profiles, one active session for each, the question before a foreign entry is replaced, and the
restart after a change. The window hides them so far. This feature shows them: Change (profile, region), Options with
General and Profiles, the Replace question and the message about a stopped session. The service gets two commands.

## Technical Context

**Language/Version**: Rust 1.100.1, edition 2024

**Primary Dependencies**: those of 005; nothing new

**Storage**: `workspace.json`, unchanged in form: the profiles and the default region are in it since 002

**Testing**: `cargo test`; the new changes in `paguri_core`, the commands in `paguri_service`, the dialogs in window
tests without a display, with AWS files in a temporary folder

**Target Platform**: macOS, Windows, Linux

**Project Type**: desktop app

**Performance Goals**: switching two roles behind one name in under five seconds (SC-002); the wait is for AWS

**Constraints**: nothing of the person's is replaced without the question; a change that cannot be saved stops nothing

**Scale/Scope**: tens of profiles; one of them may have hundreds of sessions (`default` after a sync)

## Constitution Check

*Checked before research and again after design: no violation.*

| Principle | Holds? | How |
|---|---|---|
| I. Core crates without GPUI | yes | Dialogs read the snapshot and send commands. Rules for names and regions stay in `paguri_core`. |
| II. Core logic is tested | yes | "Use a profile" and "default region" come with unit tests, their commands with service tests, each dialog with window tests. |
| III. Secrets | yes | No secret is touched. The question names files, never what is in them. |
| IV. AWS files | yes | The question carries the agreement of 002: it covers what was found, and a file that changed since asks again. The copy is made by 002. |
| V. Honest about itself | yes | No new requests. Options shows only what has an effect (R5). |
| VI. Works like Leapp | yes | Names, places and rules of its documentation. Its two pages disagree about an active session whose profile changes; 002 decided: it restarts (R2). |
| VII. Libraries behind our types | yes | No new library. |
| VIII. Simplicity | yes | No new crate, trait or dependency. The labelled field and the list of regions move out of the integration form because two more places use them. |

## Project Structure

### Documentation (this feature)

```text
specs/006-named-profiles/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md
├── contracts/service.md     # the two commands, and events that the window now shows
├── contracts/window.md      # Change, Options, Replace, messages
└── tasks.md                 # by /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── paguri_core/src/workspace.rs        # use a profile, default region
├── paguri_service/
│   ├── src/lib.rs, sessions.rs         # the two commands
│   └── tests/sessions.rs
└── paguri_ui/
    ├── src/
    │   ├── fields.rs                   # new: labelled field and list of regions, from integration_form.rs
    │   ├── change.rs                   # new: Change Named Profile, Change Region, the Replace question
    │   ├── options.rs                  # new: Options with General and Profiles
    │   ├── table.rs, action_bar.rs     # Change in the menu and the bar
    │   ├── title_bar.rs                # the gear
    │   ├── messages.rs, window.rs      # stopped by another; the question in place of a message
    │   └── tests.rs
    └── examples/samples.rs             # an AWS file with an entry of somebody else
```

**Structure Decision**: the crates of `docs/ARCHITECTURE.md`; that document does not change.

## Order and risks

1. `paguri_core` and the service.
2. The Replace question (story 4): until it is there, a changed profile can end in a message without a way on.
3. Change, Named Profile and Region (story 1), then the message about a stopped session (story 2).
4. Options (story 3 and FR-004), then the samples.
5. By eye against the design, and by hand with sops, kustomize, Terraform and a container ([quickstart.md](./quickstart.md)).

| Risk | What then |
|---|---|
| Questions and dialogs lie on each other: Options, Delete, Replace, login | each closes by its own id and gives the focus back to the one below; a window test for Options with a question above it |
| `Escape` or `Enter` in the name field closes Options | the dialog asks the form first, as the form of 005 does; tested |
| SC-001 needs a KMS key and tools | only by hand, with the personal test account |

## Complexity Tracking

Nothing to justify.
