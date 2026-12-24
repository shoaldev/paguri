# Tasks: credential_process

**Input**: `specs/009-credential-process/` (`spec.md`, `plan.md`, `research.md`, `data-model.md`, `contracts/command.md`, `contracts/aws-files.md`, `contracts/window.md`, `quickstart.md`)

**Tests**: part of the task that adds the behavior (`CLAUDE.md`): the editor as unit tests and with generated files, the service with paused time and the stand-in for AWS, second processes for the socket,
interaction as window tests in `crates/paguri_ui/src/tests.rs`. No test uses the network, the keychain or `~/.aws`. Invented accounts only.

**Format**: `- [ ] T### [P?] [US?] description (paths)`. `[P]` = different files, no dependency on an unfinished task.
R1–R8 are the decisions in `research.md`. Every task leaves a workspace that builds and passes its tests.

**Decided on 2026-12-24** by the person: nothing is installed in `PATH`; a region of their own that differs is asked about (`spec.md`, Clarifications).

## Phase 1: Setup

Nothing: no new crate and no new dependency.

## Phase 2: Foundation

- [X] T001 [P] Keys for a tool as in `data-model.md` "Keys for a tool", as a `SecretString`, with `jiff`. Unit tests: the exact text, a part of a second is cut off, `Debug` shows nothing (`crates/paguri_core/Cargo.toml`, `Cargo.toml`, `crates/paguri_core/src/keys.rs`, FR-001)
- [X] T002 [P] The method, `data-model.md` `Workspace.method`, and the mark `data-model.md` `OwnedEntry.config`. Unit tests: a file without them opens and is saved without them; both survive a start; a wrong method is refused without showing it (`crates/paguri_core/src/workspace.rs`)
- [X] T003 An active session holds its keys; nothing else changes and every test stays as it is (`crates/paguri_service/src/sessions.rs`, R6)

## Phase 3: User Story 1, no keys on disk (P1)

**Goal**: with the method chosen, tools work and no key is written.

**Independent test**: choose it, start a session, run a tool and look at the files.

- [X] T004 [P] [US1] The command line of a program and a session: quotes when needed, and an error for a path of R3 that cannot be used, by the rules of the system given to the function, so that all are tested everywhere. Unit tests: spaces, letters of other languages, each refused character, `C:\Program Files (x86)`, a path that is not UTF-8 on Unix (`crates/paguri_core/src/aws_files.rs`, `lib.rs`, FR-005, R3)
- [X] T005 [US1] The editor for the config file, as `contracts/aws-files.md`: find the foreign settings of `data-model.md` "Foreign settings of the config file", take them out, put our lines in, take ours out. Unit tests: no section, a section with and without settings, header as the last line without a line break, indented settings, `[profile "p"]`, both sections of `default` in either order, the same region, another region, CRLF, a line of ours that somebody changed, a comment below the header (`crates/paguri_core/src/aws_files/document.rs`, FR-004, R1, R2)
- [X] T006 [US1] Check and put take the entry of `data-model.md` "Entry", keys or a command line; `OwnedEntry.config` is recorded and followed when it is taken out. Both copies before the first change; an entry of ours in the credentials file goes first; another session with the profile replaces the lines in one write. Tests: each row of "When it asks", both files as before after a stop, take over, a kill between record and write, clean up at the next start; `round_trip.rs` and `processes.rs` also for the config file (`crates/paguri_core/src/aws_files.rs`, `crates/paguri_core/tests/round_trip.rs`, `tests/processes.rs`, FR-004, R2, R7)
- [X] T007 [US1] The service with both methods: `Config` gets the program, read once in `main.rs`; a start writes keys or the command line; a renewal with the second writes nothing. Set method of `contracts/command.md` and the method in the snapshot. Tests with paused time: start, renew twice, stop, restart with another region and profile, take over, quit; no key in any file of the folder; the method changes with an active and a starting session, and the same method does nothing; an entry that could not be removed goes at the next start (`crates/paguri_service/src/lib.rs`, `sessions.rs`, `crates/paguri/src/main.rs`, `crates/paguri_service/tests/sessions.rs`, `tests/common/mod.rs`, FR-004, R7)
- [X] T008 [US1] Hand out of `contracts/command.md` for an active session with valid keys; every other case is an error for now. Tests: no request to AWS for a hundred questions, also in the last ten minutes; the new keys after a renewal; with both methods (`crates/paguri_service/src/lib.rs`, `sessions.rs`, `crates/paguri_service/tests/sessions.rs`, FR-001, FR-002, FR-006, R6)
- [X] T009 [US1] The question `keys` on the socket and the call that asks it, `contracts/command.md` "On the socket"; `show` stays as it is. The folder is made with `make_folder`; the user of the other side is checked on macOS and Linux; `instance.pid` is written and compared on Windows. Tests with a second process: keys arrive; 50 at once; a line without an end, one that is too long; the folder is 0700; the check of the user as a function with another number; on Windows a wrong `instance.pid` (`crates/paguri_service/src/instance.rs`, `crates/paguri_service/tests/instance.rs`, FR-002, SC-003, R5)
- [X] T010 [US1] `paguri session generate <number>` before the copy is claimed: output, error output and exit code of `contracts/command.md`. Tests run the program with a home folder of their own: without an app the first sentence, exit code 1, nothing on the standard output, no folder made, over at once; wrong arguments (`crates/paguri/src/main.rs`, new `crates/paguri/tests/command.rs`, `crates/paguri/Cargo.toml`, FR-001, FR-003)
- [X] T011 [US1] The Replace question with the texts of `contracts/window.md` for this method. Unit tests for the texts, a window test that agreeing starts the session (`crates/paguri_ui/src/change.rs`, `tests.rs`, FR-004)
- [X] T012 [US1] Options: the list of methods and the question of `contracts/window.md`. Window tests: without sessions it applies at once; with an active and a starting one it asks and lists both; Cancel shows the old method again; keyboard only (`crates/paguri_ui/src/options.rs`, `window.rs`, `tests.rs`, FR-004)

**Checkpoint**: the method works from Options to the tool. Try it with `aws configure export-credentials` and the test account.

## Phase 4: User Story 2, clear answers in the terminal (P2)

**Goal**: a tool that gets no keys shows why.

**Independent test**: ask with the app closed and with the session off.

- [X] T013 [US2] The answers of `data-model.md` "Answer to a question for keys", with the sentences of `contracts/command.md`: not active, not there, ended without a network or for another reason. Tests: each of them; a sentence is one line, also with a line break in an alias; `secrets.rs` sends a key through each (`crates/paguri_service/src/sessions.rs`, `lib.rs`, `crates/paguri_service/tests/sessions.rs`, `tests/secrets.rs`, FR-002, FR-003)
- [X] T014 [US2] Keys that ended without a failure: the question looks at the clock and waits for the renewal, 20 seconds at most; the socket holds the connection as long, and the command 25 seconds. Tests with paused time: after a sleep the new keys; the renewal fails; the session stops meanwhile; nothing comes for 20 seconds; ten wait and one request goes to AWS; `show` is answered meanwhile (`crates/paguri_service/src/sessions.rs`, `instance.rs`, `crates/paguri_service/tests/sessions.rs`, `tests/instance.rs`, SC-002, R6)

**Checkpoint**: every failure has its sentence.

## Phase 5: User Story 3, the command is there (P2)

**Goal**: nothing to install, and a word when the path cannot be used.

**Independent test**: choose the method on a clean computer; move the app and start a session.

- [X] T015 [US3] With this method a start looks first whether the program is there and its path can be used; else it fails before anything is asked or written, with the messages of `contracts/window.md`. With the other method neither matters. Tests: both errors, no request to AWS, both files untouched; unit tests for the messages (`crates/paguri_service/src/sessions.rs`, `lib.rs`, `crates/paguri_service/tests/sessions.rs`, `crates/paguri_ui/src/messages.rs`, FR-005, R3)

**Checkpoint**: every story is complete.

## Phase 6: Close

- [X] T016 [P] `docs/ARCHITECTURE.md`: keys of an active session only in memory with this method, `jiff` in `paguri_core`, `instance.pid`, no `--version` yet, what is built so far. `README.md`: the second method. The two sentences of 002 and 006 that `plan.md` names (`docs/ARCHITECTURE.md`, `README.md`, `specs/002-aws-files/contracts/aws-files.md`, `specs/006-named-profiles/contracts/window.md`)
- [X] T017 [P] What R3 and R5 leave to 011: the folder on Windows, the path of an AppImage, the pipe in the security review (`specs/011-release/spec.md`)
- [X] T018 [P] The samples with the method, and the messages of story 3 on demand (`crates/paguri_ui/examples/samples.rs`)
- [X] T019 Compare Options with `../shoal-design/paguri/exports/Options.png`, card 1; correct what differs from `contracts/window.md` (`crates/paguri_ui/src/options.rs`)
- [X] T020 The three gates of `CLAUDE.md` over the whole workspace (`Cargo.toml`)
- [ ] T021 By hand, by the person: the table "By hand" of the quickstart with the personal test account (SC-001 to SC-003). Write down the results, and what was not tried, for each system (`specs/009-credential-process/quickstart.md`)
- [ ] T022 By the person: card 2 of `Options.html` goes from the design, or says what is true now (`../shoal-design/paguri/tools/screens.py`)
- [ ] T023 The gates in CI on the three systems. Needs a push, so ask first (`.github/workflows/ci.yml`)

## Dependencies

- Foundation: T001, T002 and T003 need nothing.
- Story 1: T005 → T006 → T007 → T008 → T009 → T010. T006 needs T002; T007 also needs T003 and T004; T008 needs T001. T011 and T012 need T007.
- Story 2: T013 needs T008 and T010; T014 needs T009 and T013.
- Story 3: T015 needs T004 and T007. It needs nothing of story 2.
- T016 to T018 need all code; T019 needs T012 and T018; T020 comes after all code. T021 to T023 need a person.

## In parallel

- T001, T002 and T003.
- Story 1: T004 beside T005; T011 or T012 beside T008 to T010 (both change `tests.rs` of the window).
- Story 2 and story 3 change the same files: one after the other.
- Close: T016, T017 and T018.

## Strategy

1. Phases 2 and 3 are the smallest version worth having. T001 to T010 can be tried with real tools before the window knows the method, by writing it into `workspace.json` of a development build.
2. Story 2 before daily use: its waiting is what keeps a tool going after a sleep.
3. Story 3 is one task. Then the close.
