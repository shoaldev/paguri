# Tasks: Named profiles and Options

**Input**: `specs/006-named-profiles/` (`spec.md`, `plan.md`, `research.md`, `data-model.md`, `contracts/service.md`,
`contracts/window.md`, `quickstart.md`)

**Tests**: part of the task that adds the behavior (`CLAUDE.md`): rules in `paguri_core` as unit tests, commands in
`crates/paguri_service/tests/sessions.rs`, interaction as window tests in `crates/paguri_ui/src/tests.rs` with AWS files in a
temporary folder. No test uses the network, the keychain, a display or `~/.aws`.

**Format**: `- [ ] T### [P?] [US?] description (paths)`. `[P]` = different files, no dependency on an unfinished task.
R1–R10 are the decisions in `research.md`. Every task leaves a workspace that builds and passes its tests.

## Phase 1: Setup

- [X] T001 [P] The icons star-empty and check, copied unchanged from `../paguri-design/icons` at `5d8fe10` and named; chevron-right too if the arrow of a submenu is not drawn without it (`crates/paguri_ui/assets/icons/`, `crates/paguri_ui/src/assets.rs`)

## Phase 2: Foundation

- [X] T002 [P] Move the labelled field and the searchable list of regions out of the integration form, without a change of behavior: a region that is not in the list but in use stays in it. The window tests of 005 pass as they are (new `crates/paguri_ui/src/fields.rs`, `crates/paguri_ui/src/integration_form.rs`, `lib.rs`)
- [X] T003 [P] `MainWindow::ask` takes the name of the button that agrees and any content instead of only a text, so that Replace and the list of sessions can use it; Delete of a session and of an integration look and work as before, and their tests pass (`crates/paguri_ui/src/window.rs`, `sidebar.rs`)

## Phase 3: User Story 4, replace what I had (P1)

**Goal**: a name that is already in the AWS files can be taken over. First, because a changed profile can end in this question.

**Independent test**: a foreign entry in the credentials file, start a session with its profile, agree: the session is active and the
copy has the old entry.

- [X] T004 [US4] The Replace question in place of the message of 004: texts for the credentials file, the config file and both; each path and copy as in the question, with `~` for the home folder; Replace starts again with the agreement, Cancel sends nothing; focus on Cancel; a second question about the same session replaces the first. `messages::in_use` goes. Unit tests for the texts and `~`; window tests: Cancel leaves the file as it is, Replace makes the session active and keeps the copy, a file that changed in between asks again, only the keyboard (new `crates/paguri_ui/src/change.rs`, `window.rs`, `messages.rs`, `lib.rs`, `tests.rs`, FR-005, R8)

**Checkpoint**: story 4 works on its own.

## Phase 4: User Story 1, use my team's name (P1)

**Goal**: a session gets the name the team agreed on, also a new one, and another region.

**Independent test**: Change, Named Profile, a new name on an active session: it is active under the new name and the old entry is gone.

- [X] T005 [P] [US1] The change "use a profile" with the rules of `data-model.md` Named profile, `name`: adds a new name, takes one that exists, saved as a whole; unit tests, also for an unknown session, which adds no name, and for two names that differ only in case (`crates/paguri_core/src/workspace.rs`, R3, R4)
- [X] T006 [US1] Command Use profile: restarts the session if it runs, nothing if it has the profile already. Tests: active, starting and inactive; the old entry goes and the new one comes; a foreign entry under the new name asks and leaves the session inactive; another session active with that name stops only when the keys are there; a change that cannot be saved stops nothing (`crates/paguri_service/src/lib.rs`, `sessions.rs`, `crates/paguri_service/tests/sessions.rs`, FR-001, R2)
- [X] T007 [US1] Change Named Profile: the list with search, "Add a new named profile" always last, the text field in its place, the check when Change is pressed, the line about an active session, keys, closing when the session goes. Window tests for each rule of `contracts/window.md`, Change Named Profile (`crates/paguri_ui/src/change.rs`, `tests.rs`, FR-001, R3)
- [X] T008 [US1] Change Region in the same way, by the command Change session; window tests, also for a region that is not in the list (`crates/paguri_ui/src/change.rs`, `tests.rs`, FR-007)
- [X] T009 [US1] Both in the menu of a session, as the submenu Change after Start, and in the bar, where they were drawn but disabled; focus goes back to the table. Window tests by mouse and by keyboard; the tests of 004 that count menu entries and Tab stops follow (`crates/paguri_ui/src/table.rs`, `action_bar.rs`, `tests.rs`, FR-001, FR-007)

**Checkpoint**: stories 4 and 1 give what sops and kustomize need.

## Phase 5: User Story 2, switch roles behind one name (P1)

**Goal**: starting the second session says what happened to the first.

**Independent test**: two sessions with one profile, start one, then the other: one message with both names and the profile.

- [X] T010 [US2] The message "stopped by another": alias and role of both, the profile, information, leaves by itself; a session without a role shows its alias only. Unit tests for the text, a window test for the switch (`crates/paguri_ui/src/messages.rs`, `window.rs`, `tests.rs`, FR-006, R7)

## Phase 6: User Story 3, tidy up (P2)

**Goal**: Options with General and Profiles.

**Independent test**: rename a used profile and delete another in Options; the sessions follow.

- [X] T011 [P] [US3] The change "set the default region" with the rule of `data-model.md` Options, `default_region`: existing sessions stay, new ones and those of a sync get it; unit tests (`crates/paguri_core/src/workspace.rs`, FR-004, R6)
- [X] T012 [US3] Command Set default region; tests: the snapshot has it, an active session goes on, it is there after a restart (`crates/paguri_service/src/lib.rs`, `sessions.rs`, `crates/paguri_service/tests/sessions.rs`, FR-004)
- [X] T013 [US3] Options from the gear: the dialog with its title, two tabs with the role of a tab, Done; General with the default region, the two fixed lines and their texts; no session duration (010). Window tests: opens and closes with each key, a chosen region applies at once, tabs by keyboard; the test of 004 that counts Tab stops follows (new `crates/paguri_ui/src/options.rs`, `title_bar.rs`, `window.rs`, `lib.rs`, `tests.rs`, FR-002, FR-004, R5, R9)
- [X] T014 [US3] The tab Profiles: the list with its order and numbers of sessions, adding, renaming in the field at the top, wrong and used names said below it, `default` without buttons. Window tests for each rule of `contracts/window.md`, Profiles, but Delete; also that `Escape` while renaming leaves Options open (`crates/paguri_ui/src/options.rs`, `tests.rs`, FR-003, R9)
- [X] T015 [US3] Delete a profile: the question above Options with alias and role of each session, in a list that scrolls; without sessions; with an active one. Window tests: Cancel and Delete, the sessions go to `default`, Options stays open with the focus in it, a Replace question can lie above it (`crates/paguri_ui/src/options.rs`, `tests.rs`, FR-003, R2, R9)

## Phase 7: Close

- [X] T016 The samples get a foreign entry `billing-audit` in their own credentials file (`crates/paguri_ui/examples/samples.rs`)
- [X] T017 [P] `README.md`: named profiles and Options are there; samples link to `specs/006-named-profiles/quickstart.md` (`README.md`)
- [X] T018 The three gates of `CLAUDE.md`, over the whole workspace (`Cargo.toml`)
- [X] T019 Compare the dialogs, drawn off screen, with `../paguri-design/exports/SessionActions.png` card 5, `Profiles.png` cards 1, 2 and 4, and `Options.png`; correct what differs, but for the differences of R5, R7 and R9 (`crates/paguri_ui/src/`)
- [ ] T020 By hand: both tables of `specs/006-named-profiles/quickstart.md`, with the personal test account, a KMS key, sops, kustomize, Terraform and Docker (SC-001, SC-002). Write down the results, and what was not tried
- [ ] T021 The gates in CI on the three systems. Needs a push, so ask first (`.github/workflows/ci.yml`)

## Dependencies

- T002 and T003 come before every dialog. T004 needs T003. T001 is needed by T007, T009 and T014.
- Story 1: T005 → T006 → T007 → T008 → T009; T007 also needs T002 and `change.rs` of T004.
- Story 2: T010 needs nothing but the frame of 004.
- Story 3: T011 → T012 → T013 → T014 → T015; T013 needs T002, T015 needs T003 and T004.
- T016 needs T004. T018 comes after all code, T019 before the last run of it. T020 and T021 need a person.

## In parallel

- T001, T002 and T003.
- T005 beside T004; T011 beside T007 to T010.
- Within a story little: the tasks share `change.rs`, `options.rs`, `window.rs` and `tests.rs`.

## Strategy

1. Phases 1 to 4: a team's name works with sops and kustomize. Stop there and try it by hand.
2. Story 2 is small and completes the daily switch of roles.
3. Story 3, then the close.
