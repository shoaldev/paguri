# Tasks: AWS Single Sign-On in the app

**Input**: `specs/005-integrations/` (`spec.md`, `plan.md`, `research.md`, `data-model.md`, `contracts/service.md`,
`contracts/window.md`, `quickstart.md`)

**Tests**: part of the task that adds the behavior (`CLAUDE.md`): rules in `paguri_core` as unit tests, the service in
`crates/paguri_service/tests/integrations.rs` with the stand-in for AWS and a clock that the test moves, interaction as
window tests in `crates/paguri_ui/src/tests.rs`. No test uses the network, the keychain, a display or `~/.aws`.

**Format**: `- [ ] T### [P?] [US?] description (paths)`. `[P]` = different files, no dependency on an unfinished task.
R1–R13 are the decisions in `research.md`. Every task leaves a workspace that builds and passes its tests.

## Phase 1: Setup

- [ ] T001 **Gate**: 004 builds and passes in CI on macOS, Linux and Windows (004, T003 and T029). Needs a push, so ask first. If one fails, correct it before Phase 3 changes the window (`.github/workflows/ci.yml`, `specs/004-main-window/research.md`)
- [ ] T002 [P] Try on macOS: a throw-away program with `gpui-kit`, in a bundle made and signed as in `quickstart.md`, sets its identity and shows a notification with a button; does macOS ask, does it appear, does the answer arrive? Write the result into R10 and correct the steps. The program is not kept (`specs/005-integrations/research.md`, `quickstart.md`)
- [X] T003 [P] The icons edit, sign-out and info, copied unchanged from `../paguri-design/icons` at `5d8fe10` and named (`crates/paguri_ui/assets/icons/`, `crates/paguri_ui/src/assets.rs`)

## Phase 2: Foundation

- [X] T004 [P] `AccountRole` moves to `paguri_core`; the 34 regions of R12, sorted, each valid as a region and once, with a unit test (`crates/paguri_core/src/integration.rs`, `crates/paguri_aws/src/portal.rs`, `lib.rs`, `crates/paguri_service/src/sso.rs`, R4, R12)
- [X] T005 `Sso`: sign in with a URL and a region gives the sign-in back; keep; login; extend, 15 minutes before the end; a refusal removes the refresh token, a missing network does not; `data-model.md` `Login.ends_at` and `Login.extends`. The tests of 003 follow; new ones for each call, also that `login` makes no request (`crates/paguri_service/src/sso.rs`, `tests/sso.rs`, `examples/sso.rs`, R2, R6)
- [X] T006 The frame of the service: `Config` gets the `Sso`; the snapshot has a state for each integration and the login that waits; Failed says what it is about; at the start the keychain says who is signed in, without a request. Window, program, example and the tests of 002 to 004 follow without a change of behavior. Tests: signed in and signed out after a restart, a locked keychain (`crates/paguri_service/src/lib.rs`, `sessions.rs`, new `integrations.rs`, `tests/integrations.rs`, `tests/sessions.rs`, `tests/secrets.rs`, `crates/paguri_ui/src/window.rs`, `sidebar.rs`, `tests.rs`, `crates/paguri_ui/examples/samples.rs`, `crates/paguri_ui/Cargo.toml`, `crates/paguri/src/main.rs`, FR-008, R1, R6)

## Phase 3: User Story 1 — From nothing to a working tool (P1) 🎯 MVP

**Goal**: add an integration, log in, and every role is a session that starts.

**Independent test**: `samples -- 0`: fill in the form, wait for "allowed", start a session.

- [X] T007 [US1] The change "sync" for an integration without sessions: one for each account and role, named after the account, sorted, each once, profile `default`, default region; saved as a whole; `data-model.md` `Integration.id`, `Integration.start_url`, `Integration.region`, and Session from an integration; unit tests, also for two integrations with one start URL (`crates/paguri_core/src/workspace.rs`, FR-002, R4)
- [X] T008 [US1] Add integration in the service: checks, signs in, adds it when the code comes, keeps the login, gets the roles, syncs; one login at a time with a queue; Cancel; answers to cancelled work are dropped. Tests: the whole path to the credentials file, a wrong URL and no network and a locked keychain add nothing, denied and timed out leave it signed out, Cancel before and after the code, no roles, no token in a snapshot, an event or its `Debug` (`crates/paguri_service/src/integrations.rs`, `lib.rs`, `tests/integrations.rs`, `tests/secrets.rs`, FR-001, FR-002, R2, R3)
- [X] T009 [P] [US1] Titles, texts and kinds for integrations, for each line of `contracts/window.md`, Messages, that concerns login and roles; the kind "information" in blue; unit tests (`crates/paguri_ui/src/messages.rs`)
- [X] T010 [US1] The form Add New Integration, from the sidebar (line and +) and the first run: fields, checks before a request with the rules of `data-model.md` `Integration.alias`, `Integration.start_url` and `Integration.region`, busy, failures in place, what was typed stays, keys; window tests for each rule of `contracts/window.md`, The form (`crates/paguri_ui/src/integration_form.rs`, `window.rs`, `sidebar.rs`, `lib.rs`, `tests.rs`, FR-001, R2, R12)
- [X] T011 [US1] The login window: follows the snapshot, takes the place of the form, opens the browser once for each code, only `https://`; Open the page again; Cancel; closes by itself. Failures of a login appear as messages. Window tests with the address that was opened (`crates/paguri_ui/src/integration_form.rs`, `window.rs`, `tests.rs`, R12)
- [X] T012 [US1] The state of an integration in the sidebar: green dot, empty circle, turning icon; in the name and the tooltip as well; window tests (`crates/paguri_ui/src/sidebar.rs`, `tests.rs`, FR-008)
- [X] T013 [US1] The samples with the stand-in for AWS: logins are allowed by themselves after some seconds, the page is `https://example.com`, "Data Platform" stays refused, the keychain is in memory (`crates/paguri_ui/examples/samples.rs`, `crates/paguri_ui/Cargo.toml`, R13)

## Phase 4: User Story 2 — Keep up with changes (P1)

**Goal**: a sync brings what is new and keeps what the person set.

**Independent test**: the service tests with a stand-in whose roles change.

- [X] T014 [US2] The change "sync" for an integration that has sessions: the table of R4, and which sessions went; unit tests: id, profile, region and pin stay, a new account name becomes the alias, a removed role goes, an empty list, sessions of others are untouched, a deleted session returns (`crates/paguri_core/src/workspace.rs`, FR-003, R4)
- [X] T015 [US2] Command Sync: logs in if needed, by the queue of T008; side by side for those signed in; a second one for a busy integration does nothing; "not signed in" logs in once; stops the active sessions that went. Tests: a failure in the second page of accounts and a file that cannot be written change and stop nothing, two logins one after the other, Cancel empties the queue (`crates/paguri_service/src/integrations.rs`, `sessions.rs`, `tests/integrations.rs`, FR-003, FR-004, R3, R4)
- [X] T016 [US2] Sync in the top bar for every integration, also those logged out; disabled without one; turns while one is busy. The menu of an integration with Sync, by mouse and by the keys of `contracts/window.md`; focus goes back. The messages of a sync that failed. Window tests (`crates/paguri_ui/src/title_bar.rs`, `sidebar.rs`, `window.rs`, `messages.rs`, `tests.rs`, FR-004)

## Phase 5: User Story 3 — The login ends (P1)

**Goal**: nobody is surprised by the end of a login, and one click goes on.

**Independent test**: the service tests with a login of 20 minutes; by hand a session duration of 15 minutes in the test account.

- [X] T017 [US3] Start with an ended login: keys, "not signed in", login, keys once more; several sessions wait for one login and start before the sync is done; Cancel and Stop make them inactive without a message; a failed login gives one Failed; a renewal never opens the browser. Tests for each (`crates/paguri_service/src/sessions.rs`, `integrations.rs`, `tests/integrations.rs`, FR-007, R7)
- [X] T018 [US3] The end of a login, `data-model.md` When a login ends: extend 15 minutes before while a session is active; Login ends once, also when a session becomes active later; at the end, or when AWS refuses, the sessions of this integration stop and Login ended comes once. Tests: extended, refused, never extendable, no network, refused by AWS in the middle, a refusal of an older login, asleep past the end, two integrations (`crates/paguri_service/src/integrations.rs`, `sessions.rs`, `lib.rs`, `tests/integrations.rs`, FR-006, R6)
- [X] T019 [US3] Command Log in, also while signed in: a new login replaces the old, a failed one leaves it; tests (`crates/paguri_service/src/integrations.rs`, `lib.rs`, `tests/integrations.rs`, FR-006)
- [X] T020 [US3] Messages "login ends at" with the local time and "login ended", with the button Log in, which stay until closed, replaced or logged in; `jiff` 1.1 in `[workspace.dependencies]`; the old "login ended" of a session that starts goes. Window tests, also for one and two sessions (`Cargo.toml`, `crates/paguri_ui/Cargo.toml`, `crates/paguri_ui/src/messages.rs`, `window.rs`, `tests.rs`, FR-006, R11)
- [X] T021 [US3] System notifications for both, `contracts/window.md`, System notifications: identity of the app, tag for each integration, Log in, Later, a click on the text, taken back by a new login; window tests with what was shown and a pressed button (`crates/paguri_ui/src/notifications.rs`, `lib.rs`, `window.rs`, `tests.rs`, FR-006, R10)

## Phase 6: User Story 4 — Rename and leave (P3)

**Goal**: rename an integration, log out of it, delete it.

**Independent test**: `samples`: rename; log out, sync, and see profile, region and pin again; delete.

- [X] T022 [US4] The changes rename, forget sessions and delete, and the sync that uses what was remembered; `data-model.md` `Integration.alias`, `Integration.remembered`, `Remembered.account_id`, `Remembered.role`, `Remembered.profile`, `Remembered.region`, `Remembered.pinned`; the check of the file covers them, a file without the field opens. Unit tests, also for a profile renamed or deleted in between and logging out twice (`crates/paguri_core/src/integration.rs`, `workspace.rs`, FR-005, FR-009, R5)
- [X] T023 [US4] Commands Rename, Log out and Delete: cancel what runs, stop the sessions, sign out, change the workspace; the table of R8. Tests for each row of it, during a login and during a sync, and that the keychain and the credentials file hold nothing afterwards (`crates/paguri_service/src/integrations.rs`, `lib.rs`, `tests/integrations.rs`, FR-005, FR-009, R8)
- [X] T024 [US4] Edit, Logout and Delete in the menu: the form with only Alias to change, the question before Delete with the number of sessions, the messages of a logout that failed; window tests, also that Cancel deletes nothing (`crates/paguri_ui/src/sidebar.rs`, `integration_form.rs`, `window.rs`, `messages.rs`, `tests.rs`, FR-005, FR-009, R9)

## Phase 7: Close

- [X] T025 [P] `docs/ARCHITECTURE.md`: `notify-rust` goes, `jiff` comes, notifications in `paguri_ui`, what an integration remembers; `README.md`: what the app can do now (`docs/ARCHITECTURE.md`, `README.md`)
- [X] T026 The three gates of `CLAUDE.md` here, over the whole workspace (`Cargo.toml`)
- [X] T027 Compare the samples with `../paguri-design/exports/AddIntegration.png`, `SessionActions.png` card 4 and `States.png` card 2, and correct what differs (`crates/paguri_ui/src/`)
- [ ] T028 By hand: the table of `specs/005-integrations/quickstart.md`, with the personal test account (SC-001); the answer to SC-004 of 003 goes into its `research.md` R2. Write down the results, and what was not tried
- [ ] T029 The gates in CI on the three systems. Needs a push, so ask first (`.github/workflows/ci.yml`)
- [ ] T030 A week of daily use by the people who build Paguri (SC-002); what was missing goes into `specs/005-integrations/quickstart.md`

## Dependencies

- T001 can wait for the push while Phase 2 is done; it should be answered before T010.
- T004 → T005 → T006. Everything after needs T006.
- Story 1: T007 → T008 → T010 → T011; T009 before T011; T012 needs T006, T013 needs T008.
- Story 2 needs T007 and T008: T014 → T015 → T016. Story 3 needs T008: T017 → T018 → T019 → T020 → T021; T021 also
  needs the answer of T002 only for what can be checked by hand. Story 4 needs T014 and T015, and T024 the menu of T016:
  T022 → T023 → T024.
- Stories 2 and 3 do not need each other. T025 to T030 come last; T027, T028 and T030 need a person.

## In parallel

- T002, T003 and T004, while CI runs for T001.
- Story 1: T009 beside T007 and T008.
- Story 2 or 3: core or service work beside the window work of the story before, for example T014 beside T011.
- Within a story little: the tasks share `integrations.rs`, `window.rs` and `tests.rs`.

## Strategy

1. Phases 1 to 3 give the first version that works with a real account. Stop there and try it (SC-001).
2. Story 2, then 3: from there it can be used every day.
3. Story 4, then the close. A week of use (T030) can begin before story 4 is done.
