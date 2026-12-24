# Implementation Plan: credential_process

**Branch**: `feat/009-credential-process` | **Date**: 2026-12-24 | **Spec**: [spec.md](./spec.md)

## Summary

With `credential-process-method` a started session writes two lines into the AWS config file instead of keys into the credentials file. They make AWS tools run the program of Paguri, which asks the app that runs over
the socket of 008 and prints the keys. The service keeps the keys in memory and answers from there. Options gets the choice.

## Technical Context

**Language/Version**: Rust 1.100.1, edition 2024

**Primary Dependencies**: none new. `jiff` 1.1, until now only in `paguri_ui`, also in `paguri_core`, to write the end of the keys. `interprocess` 2.4 as before

**Storage**: the AWS config file; `workspace.json` gets the method and a mark for entries in that file; on Windows `instance.pid` beside it

**Testing**: `cargo test`; generated files for the editor, paused time and the stand-in for AWS, second processes for the socket, window tests

**Target Platform**: macOS, Windows, Linux

**Project Type**: desktop app with one command

**Performance Goals**: an answer under 100 ms (SC-001); 4 ms were measured (research R4)

**Constraints**: `unsafe` is forbidden; the command must not start anything; the config file is the person's

**Scale/Scope**: tens of sessions, tens of questions at once

## Constitution Check

*Checked before research and again after design: no violation.*

| Principle | Holds? | How |
|---|---|---|
| I. Core crates without GPUI | yes | The editor is in `paguri_core`, the socket and the answers in `paguri_service`. The window sends one command. |
| II. Core logic is tested | yes | Every task brings its tests. Another user and Windows by hand are in the quickstart. |
| III. Secrets | yes | Less on disk than before. Keys go over a socket of the user to a process of the user, and to its standard output, which is what the feature is. Never in a sentence or a `Debug`. |
| IV. AWS files | yes | Lines are added and taken out by the rules of 002; foreign ones only after the question and a copy. |
| V. Honest about itself | yes | No new contact. |
| VI. Works like Leapp | yes | Same names and default. Leapp needs its command installed; Paguri does not (decided by the person). |
| VII. Libraries behind our types | yes | `interprocess` stays in `paguri_service::instance`, `jiff` inside `paguri_core::keys`. |
| VIII. Simplicity | yes | No new crate, trait or dependency. One program. |

## Project Structure

### Documentation (this feature)

```text
specs/009-credential-process/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md
├── contracts/command.md, contracts/aws-files.md, contracts/window.md
└── tasks.md                           # by /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── paguri_core/
│   ├── src/keys.rs                 # keys as a tool wants them
│   ├── src/workspace.rs            # the method, OwnedEntry.config
│   ├── src/aws_files.rs            # keys or a command line; the command line of a program
│   ├── src/aws_files/document.rs   # our lines in a section of the config file
│   └── tests/round_trip.rs, processes.rs
├── paguri_service/
│   ├── src/lib.rs                  # commands, snapshot, Config.program, errors
│   ├── src/sessions.rs             # keys in memory, both methods, answers
│   ├── src/instance.rs             # the second question, who may ask, asking
│   └── tests/sessions.rs, instance.rs, secrets.rs, processes.rs
├── paguri_ui/
│   ├── src/options.rs, window.rs, change.rs, messages.rs, tests.rs
│   └── examples/samples.rs
└── paguri/
    ├── src/main.rs                 # `session generate` before anything else
    └── tests/command.rs            # new: without an app
```

**Structure Decision**: the crates of `docs/ARCHITECTURE.md`. That document changes with the code: where the keys of an active session are, `jiff`, `instance.pid`, what is built so far.
Changed with the code as well: "never adds anything to the config file" in the contract of 002, the fixed Method in that of 006.

## Order and risks

1. The files in `paguri_core`: most of the rules, and no app needed.
2. The service with both methods, then the socket and the command. From here it can be tried with real tools.
3. Options.
4. Stories 2 and 3: what is said when something is missing.
5. By hand, Windows and the second user last.

| Risk | What then |
|---|---|
| Windows is only read about: quotes in `cmd`, the pipe, the console | the milestone is not done there until someone went through the quickstart |
| A tool that reads the entry in another way than the three that were measured | the default stays `credential-file-method`, and the text says that some tools cannot |
| The list of `gpui-component` cannot show two lines for a choice | the names in the list, the text below the field |
| `sessions.rs` is where everything meets | the change to keys in memory is a step of its own, with all tests as they are |

## Complexity Tracking

Nothing to justify.
