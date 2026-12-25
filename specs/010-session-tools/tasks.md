# Tasks: Session tools

**Input**: `specs/010-session-tools/` (`spec.md`, `plan.md`, `research.md`, `data-model.md`, `contracts/service.md`, `contracts/window.md`, `quickstart.md`)

**Tests**: part of the task that adds the behavior (`CLAUDE.md`). No test uses the network, the keychain or `~/.aws`. Invented accounts only.

**Format**: `- [ ] T### [P?] [US?] description (paths)`. `[P]` = different files, no dependency on an unfinished task.
R1–R8 are the decisions in `research.md`. Every phase leaves a workspace that builds and passes its tests.

## Phase 1: Foundation

- [X] T001 [P] Account number, role ARN and whether there is a console, as `data-model.md` "What a session has to copy", with unit tests (`crates/paguri_core/src/session.rs`, FR-003)
- [X] T002 [P] Filter, `data-model.md` `Filter.providers`, `Filter.profiles`, `Filter.regions` and `Filter.integrations`, and `rows` that combines it with section and search. Unit tests: each kind, several values, all together (`crates/paguri_core/src/list.rs`, FR-004)
- [X] T003 Segments and the length of a console session: `data-model.md` `Segment.name`, `Segment.filter`, `Workspace.segments`, `Workspace.console_hours`. Unit tests: kept and not written when default, replace, delete, names, a renamed and a deleted profile, a broken file (`crates/paguri_core/src/workspace.rs`, FR-004, FR-006)
- [X] T004 [P] `data-model.md` `Layout.hidden` and `Layout.segments`, with unit tests (`crates/paguri_core/src/layout.rs`, FR-005)

## Phase 2: User Story 1, the web console (P1)

**Goal**: the console opens as the role of a session. **Independent test**: for a Single Sign-On and a chained session.

- [X] T005 [US1] The address of a console, `contracts/service.md` "Requests to AWS". Tests with the stand-in: what is sent, with and without a length, refused once and twice, busy, no network, an answer without a token, nothing secret in errors (`Cargo.toml`, `crates/paguri_aws/`, FR-001, FR-002, R1, R2, R4)
- [X] T006 [US1] The console in the service: `data-model.md` "Console", commands and events of `contracts/service.md`. Tests: active and inactive session, which keys, chained without a length, a login of an integration, of a company and a code on the way, cancel, log out, IAM User refused, no address in what is said (`crates/paguri_service/`, FR-001, FR-002, R3)
- [X] T007 [US1] Menu, bar and Ctrl or Command with a click; `Background` opens the address; messages. Window tests (`crates/paguri_ui/src/`, FR-001)
- [X] T008 [US1] Session duration in Options. Window test (`crates/paguri_ui/src/options.rs`, FR-006)

**Checkpoint**: the console opens.

## Phase 3: User Story 2, Copy (P2)

**Goal**: what a person needs is on the clipboard. **Independent test**: copy each and paste it.

- [X] T009 [US2] The submenu Copy, and the warning. Window tests: what is on the clipboard, which entries each kind of session has (`crates/paguri_ui/src/table.rs`, `background.rs`, `messages.rs`, FR-002, FR-003)

## Phase 4: User Story 3, narrow the list (P2)

**Goal**: filters, and segments that stay. **Independent test**: save one and use it after a restart.

- [X] T010 [US3] The row of filters, its button, and what is said when nothing fits. Window tests (`crates/paguri_ui/src/filters.rs`, `title_bar.rs`, `table.rs`, `window.rs`, FR-004)
- [X] T011 [US3] Segments: save, apply, leave, delete, fold. Window tests, also after a restart (`crates/paguri_ui/src/filters.rs`, `sidebar.rs`, FR-004)

## Phase 5: User Story 4, columns (P3)

**Goal**: only the columns that are wanted. **Independent test**: hide one and restart.

- [X] T012 [US4] The menu of columns. Window test, also after a restart (`crates/paguri_ui/src/table.rs`, FR-005)

## Phase 6: Close

- [X] T013 [P] `docs/ARCHITECTURE.md` and `README.md` (dependencies, data, what is built)
- [X] T014 [P] The samples: an answer for the console, two segments as in the design (`crates/paguri_ui/examples/samples.rs`)
- [X] T015 Compare the window with `../shoal-design/paguri/exports/SessionActions.png` and `Options.png`; correct what differs from `contracts/window.md`
- [X] T016 The three gates of `CLAUDE.md` over the whole workspace
- [X] T017 By hand, by the person: both tables of the quickstart with the personal test account, also the comparison with Leapp (SC-001, SC-002). Write down the results, and what was not tried (`specs/010-session-tools/quickstart.md`)
- [X] T018 The gates in CI on the three systems. Needs a push, so ask first (`.github/workflows/ci.yml`)

## Dependencies

T003 needs T002. T005 → T006 → T007 → T009; T006 needs T001 and T003. T008 needs T003. T010 needs T002, T011 needs T003, T012 needs T004. T013 to T016 come after all code. T017 and T018 need a person.

## Strategy

Phases 1 and 2 are the smallest version worth having. Stories 2 to 4 follow one by one: they change the same files of the window. In parallel: T001, T002 and T004; T013 and T014.
