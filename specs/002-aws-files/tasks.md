# Tasks: Sessions and safe AWS files

**Input**: `specs/002-aws-files/` (`spec.md`, `plan.md`, `research.md`, `data-model.md`, `contracts/`, `quickstart.md`)

**Tests**: part of the task that adds the behavior (`CLAUDE.md`), not tasks of their own, except the four that
measure a success criterion. No test uses the network, `~/.aws` or the environment of the person.

**Format**: `- [ ] T### [P?] [US?] description (paths)`. `[P]` = different files, no dependency on an unfinished task.
A dependency is added to `Cargo.toml` by the task that first uses it.

## Phase 1: Setup

- [X] T001 Create the workspace: versions in `[workspace.dependencies]`, `unsafe_code = "forbid"`, clippy lints against `dbg!` and `todo!`, and the empty crates `paguri_core` and `paguri_service` (`Cargo.toml`, `Cargo.lock`, `crates/paguri_core/`, `crates/paguri_service/`); the package of 001 still builds by itself
- [X] T002 Run the three gates on macOS, Windows and Linux for every pull request, without installing Linux libraries; correct the comment at the top (`.github/workflows/ci.yml`, FR-014)

## Phase 2: Foundation

What every story needs. Nothing here knows about the AWS files.

- [X] T003 [P] `ProfileName` with the rules of `data-model.md` `ProfileName`; tests for each allowed character, others, and the empty name (`crates/paguri_core/src/profile.rs`, FR-006)
- [X] T004 [P] `Keys`: `data-model.md` `Keys.access_key_id`, `Keys.secret_access_key`, `Keys.session_token`, `Keys.ends_at`, in `secrecy` types, `Debug` with the end only, line breaks and control characters refused; tests (`crates/paguri_core/src/keys.rs`, FR-013)
- [X] T005 [P] Lock, and atomic replace: temporary file `.paguri-*.tmp` with mode 0600, sync, move; follow a link; refuse a read-only file; try again on Windows; removal of temporary files left behind; tests, those for links and modes only where the system has them (`crates/paguri_core/src/file.rs`, research R4 and R5, FR-010)
- [X] T006 `Session`, its kind and its state: `data-model.md` `Session.id`, `Session.alias`, `Session.kind`, `Session.profile`, `Session.region`, `Session.pinned`, `Session.state`; tests (`crates/paguri_core/src/session.rs`, FR-001, FR-002)
- [X] T007 The workspace file as in `contracts/workspace.md`: `data-model.md` `Workspace.version`, `Workspace.next_id`, `Workspace.default_region`, `Workspace.profiles`, `Workspace.sessions`, `Workspace.owned`, with `OwnedEntry.file`, `OwnedEntry.profile`, `OwnedEntry.lines`, `OwnedEntry.added_newline`, `OwnedEntry.created_file`; tests for a missing, a newer and a broken file, and that an error does not show its text (`crates/paguri_core/src/workspace.rs`, FR-012)
- [X] T008 Add, change and delete sessions; add, rename and delete profiles, with `default` always there; tests (`crates/paguri_core/src/workspace.rs`, FR-005)

**Checkpoint**: a workspace can be made, changed, saved and read again.

## Phase 3: User Story 1 — Keys go in and come out cleanly (P1)

**Goal**: an entry is written, renewed and taken out, and the rest of the file does not change.

**Independent test**: `cargo test -p paguri_core --test round_trip` and `cargo test -p paguri_service --test sessions`.

- [X] T009 [US1] The line editor, bytes in and bytes out: read sections and settings, refuse what `contracts/aws-files.md` lists under "What is not written", add an entry at the end, change its key lines in place, take it out; line endings and a missing last line break; tests per row of research R1 (`crates/paguri_core/src/aws_files/document.rs`, FR-007, FR-008)
- [X] T010 [P] [US1] SC-001: 10,000 generated files give back the original after adding and removing an entry, also with a renewal in between (`crates/paguri_core/tests/round_trip.rs`)
- [X] T011 [P] [US1] Where the files are, from values passed in: the two variables, `~/`, the home folder; tests (`crates/paguri_core/src/aws_files.rs`)
- [X] T012 [US1] Write, renew and remove an entry on disk: under the lock, record saved before and removed after as `data-model.md` `OwnedEntry` says, file read again before the move, a new file and folder made and an empty one of ours deleted; an entry somebody changed loses only our lines; tests (`crates/paguri_core/src/aws_files.rs`, FR-007, FR-008, FR-010)
- [X] T013 [P] [US1] When to renew and how long to pause, as functions of the time; tests for keys that end soon, a clock that jumps ahead, and the longest pause (`crates/paguri_core/src/keys.rs`, FR-011)
- [X] T014 [US1] The service: a thread with Tokio, commands, events and the source of keys of `contracts/service.md`; start and stop one session; shut down stops all; tests with a stand-in source (`crates/paguri_service/src/lib.rs`, `crates/paguri_service/src/sessions.rs`, `crates/paguri_service/tests/sessions.rs`, FR-001)
- [X] T015 [US1] Renew by the clock of the system every 10 seconds, try again after a network failure, stop after a refusal, when the keys end, or when somebody replaced the key lines; tests with a clock that is passed in and Tokio's paused time (`crates/paguri_service/src/sessions.rs`, `crates/paguri_service/tests/sessions.rs`, FR-011)

**Checkpoint**: a session starts, renews and stops, and both files are as before.

## Phase 4: User Story 2 — Nothing of mine is replaced without asking (P1)

**Goal**: a foreign entry is found in both files, asked about, copied and only then replaced.

**Independent test**: the tests of T018, once for each answer.

- [X] T016 [US2] In the editor: find a foreign entry in the credentials file, and role or Single Sign-On settings in the config file (`[profile p]`, quotes, wide spaces, upper case, `[default]` beside `[profile default]`); replace the first in place, also when it is there twice; take only those lines out of the second; tests (`crates/paguri_core/src/aws_files/document.rs`, research R1 and R2)
- [X] T017 [US2] The check before a start with the hash of what was found, the check again just before writing, and the copies `.before-paguri`, `.2.before-paguri` beside the path the person knows; nothing is written if a copy fails; tests (`crates/paguri_core/src/aws_files.rs`, FR-009)
- [X] T018 [US2] Ask before asking for keys; start with an agreement; ask again if the file changed in between; a refusal leaves the session off and the files alone; tests for scenarios 1 to 5 (`crates/paguri_service/src/sessions.rs`, `crates/paguri_service/tests/sessions.rs`)

**Checkpoint**: both P1 stories hold; the files of a person are safe.

## Phase 5: User Story 3 — One session per profile (P2)

**Goal**: starting a session takes the profile over from the active one, and only when it has keys.

**Independent test**: two sessions with one profile; look at the states and the file.

- [X] T019 [US3] Replace our entry by that of another session in one write; test (`crates/paguri_core/src/aws_files.rs`)
- [X] T020 [US3] Numbered starts: the active session stops once the other has its keys, stays if that fails, a pending one ends at once, a late answer is thrown away; the event "Stopped by another"; tests, also for two starts at the same time (`crates/paguri_service/src/sessions.rs`, `crates/paguri_service/tests/sessions.rs`, FR-003)
- [X] T021 [US3] A new profile or region, a renamed and a deleted profile restart active sessions, a deleted session stops first; tests, also for several active sessions that move to `default` (`crates/paguri_service/src/sessions.rs`, `crates/paguri_service/tests/sessions.rs`, FR-004, FR-005)

## Phase 6: User Story 4 — A crash leaves nothing behind (P2)

**Goal**: the next start takes out what a killed app left.

**Independent test**: `cargo test -p paguri_core --test processes`.

- [X] T022 [US4] Clean up before anything else: temporary files, then each `OwnedEntry`; one that cannot be taken out keeps its record and is reported; tests for a kill before and after the write, and for an entry changed since (`crates/paguri_core/src/aws_files.rs`, `crates/paguri_service/src/lib.rs`, `crates/paguri_service/tests/sessions.rs`)
- [X] T023 [US4] SC-002: two processes write different entries 1,000 times and none is lost (`crates/paguri_core/tests/processes.rs`)
- [X] T024 [US4] SC-003: a process that writes is killed at random moments; the file is always whole, and the clean-up leaves the original (`crates/paguri_core/tests/processes.rs`)

## Phase 7: Close

- [X] T025 SC-004: made-up keys go through every kind of error, every event, `Debug` and `workspace.json`, and do not come out (`crates/paguri_service/tests/secrets.rs`, FR-013)
- [X] T026 By hand: `quickstart.md` against the real AWS CLI, with made-up keys in a temporary folder; write down the version and the result (`specs/002-aws-files/quickstart.md`)
- [X] T027 Update what turned out different (`docs/ARCHITECTURE.md`, `specs/002-aws-files/`); say in the README how to build and test (`README.md`)
- [ ] T028 The three gates here, then in CI on the three systems once the branch is pushed (`.github/workflows/ci.yml`, FR-014)

## Dependencies

- T001 before everything. T002 any time after it.
- T003, T004 and T005 side by side; then T006, T007, T008 in order.
- **US1** needs phase 2. **US2** and **US3** need US1; they do not need each other, but both change
  `sessions.rs` and `aws_files.rs`, so do one after the other. **US4** needs T012 and T014.
- T010 and T011 can go side by side after T009; T013 needs only T004. T023 and T024 share a file.
- T025 after all stories; T026 needs T017; T027 and T028 last.

```text
T001 ─► T003 ┐
        T004 ├─► T006 ─► T007 ─► T008 ─► US1 ─► US2 ─► US3 ─► US4 ─► T025 ─► T026 ─► T027 ─► T028
        T005 ┘
```

## Strategy

1. **First stop: phases 1 to 4.** Only with both P1 stories is it safe to point this at a real AWS file; US1
   alone cannot ask about a foreign entry. Until T018, a start that meets one fails and writes nothing.
2. US3, then US4. 003 can begin after US1, since it only replaces the source of keys.
3. One commit per task or small group, each with the gates passing.
