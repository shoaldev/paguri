# Tasks: IAM Role Chained and IAM User

**Input**: `specs/007-chained-iam-sessions/` (`spec.md`, `plan.md`, `research.md`, `data-model.md`, `contracts/service.md`,
`contracts/window.md`, `quickstart.md`)

**Tests**: part of the task that adds the behavior (`CLAUDE.md`): rules in `paguri_core` as unit tests, STS in `crates/paguri_aws/tests/iam.rs`
with the stand-in for AWS, commands in `crates/paguri_service/tests/iam.rs` with the stand-in and the keychain in memory, interaction as
window tests in `crates/paguri_ui/src/tests.rs`. No test uses the network, the keychain, a display or `~/.aws`. Invented accounts only.

**Format**: `- [ ] T### [P?] [US?] description (paths)`. `[P]` = different files, no dependency on an unfinished task.
R1–R10 are the decisions in `research.md`. Every task leaves a workspace that builds and passes its tests.

User Story 2 is built before User Story 1, as `plan.md` decides: both are P1, and a chain that starts from an IAM User needs its keys and codes.

## Phase 1: Setup

- [ ] T001 By hand, by the person, with the personal account, never a company's: the table "First: what AWS answers" of the quickstart; only the names of the errors go into R3 and the answer about the role with MFA into R6. Should be done before T006; without it T006 maps the names that R3 assumes, and T025 checks them (`specs/007-chained-iam-sessions/quickstart.md`, `research.md`, R3, R6)
- [X] T002 [P] The icons `key` (Create Chained Session) and `pass-filled` (Test passed), copied unchanged from `../shoal-design/paguri/icons` at `d9727a1` and named (`crates/paguri_ui/assets/icons/`, `crates/paguri_ui/src/assets.rs`)

## Phase 2: Foundation

- [X] T003 Both kinds of session with what they need, checked when added, changed and read from the file: `data-model.md` `Session, kind iam-user.mfa_device`, `Session, kind iam-role-chained.assumer`, `Session, kind iam-role-chained.role_arn` and `Session, kind iam-role-chained.role_session_name`. An assumer that is a role needs its integration, not its session. The table shows the role of a chained session. Every `match` compiles, and tests and samples that use the old empty kinds follow. Unit tests for each rule, a chained session as assumer refused, the ARN of a security key refused, and the round trip (`crates/paguri_core/src/session.rs`, `list.rs`, `workspace.rs`, `crates/paguri_service/tests/sessions.rs`, `tests/secrets.rs`, `crates/paguri_ui/src/table.rs`, `window.rs`, `messages.rs`, `tests.rs`, `crates/paguri_ui/examples/samples.rs`, FR-007, R2, R5, R7)
- [X] T004 [P] The access keys with the rules of `data-model.md` `Access keys.ID` and `Access keys.secret`, in `secrecy` types, without their content in `Debug`; `Keys` can be read by the other core crates. Unit tests, also for a temporary key and for spaces around a pasted value (`crates/paguri_core/src/keys.rs`, FR-004, FR-007)
- [X] T005 `Draft` for the three kinds and the changes "add a draft" and "edit a session with a draft" of `data-model.md`, in place of those for a federated session; the commands Create session and Edit session in place of Add and Edit federated session, with access keys beside the draft (refused for the other kinds; an IAM User is refused until T008); event Saved, on which the form closes. 012 behaves as before: its tests only change names. Unit tests for the edit of another kind; service tests for Saved and for a draft that is refused (`crates/paguri_core/src/session.rs`, `workspace.rs`, `crates/paguri_service/src/lib.rs`, `sessions.rs`, `crates/paguri_service/tests/federated.rs`, `crates/paguri_ui/src/session_form.rs`, `window.rs`, `tests.rs`, `examples/samples.rs`, FR-008, R10)
- [X] T006 The two calls of `contracts/service.md` `paguri_aws`: `GetSessionToken` with and without device and code, 12 hours; `AssumeRole`, 1 hour; the credentials given to the one request. Reading the answer of STS is shared with `saml.rs`. Errors of its own for a refused code, refused access keys and a refused role, as in R3. The stand-in tells which key ID signed. Tests: each request, its region, who signed it, the end that AWS answers, each error, no secret, key ID or code in an error (new `crates/paguri_aws/src/iam.rs`, `lib.rs`, `saml.rs`, `stand_in.rs`, new `crates/paguri_aws/tests/iam.rs`, FR-002, FR-003, R1, R3)
- [X] T007 The access method as a list in Add, in the order of the design, AWS IAM Role Federated chosen at first; the fields follow it, and Named profile, Session Alias and Region stay when it changes. Until T010 and T016 the list has only the kinds that can be created. Window tests: change by mouse and by keyboard keeps what was typed, not shown in Edit (`crates/paguri_ui/src/session_form.rs`, `fields.rs`, `tests.rs`, FR-001, R10)

**Checkpoint**: sessions of every kind can be kept, AWS can be asked, and 012 works as before.

## Phase 3: User Story 2, use access keys safely (P1)

**Goal**: the keys are typed once, the code once in 12 hours.

**Independent test**: create an IAM User with an MFA device and start it twice, with a restart of the app between.

- [X] T008 [US2] The keychain entry with `data-model.md` `Keychain entry session-<number>.access keys` and `Keychain entry session-<number>.device, keys, end`, and `Iam` with keep, forget and source as in `contracts/service.md`. The helper for calls that block moves from `sso.rs` to `keychain.rs`. Create and Edit for an IAM User in the order of R4: session, then keychain, and back if that refuses; Edit without keys keeps them; new keys restart an active session. Delete removes the entry first. Start without a device. Tests: create, start, edit with and without keys, delete, a locked keychain at each of them, a user without an entry (new `crates/paguri_service/src/iam.rs`, `keychain.rs`, `sso.rs`, `lib.rs`, `sessions.rs`, `integrations.rs`, new `crates/paguri_service/tests/iam.rs`, `tests/common/mod.rs`, `crates/paguri/src/main.rs`, FR-003, FR-004, FR-008, R1, R4)
- [X] T009 [US2] The code: "a code is needed" from the source when no kept keys last 15 minutes or the device is another; the IAM User as the third place where sessions wait; Confirm code, Cancel code, the code in the snapshot, one user at a time. Accepted keys go to the keychain, then the waiting sessions start. Tests: first start, second start and one after a restart of the service without a code, a refused code and how often, Cancel while asked and while checked, two sessions and two users that wait, six digits only, a keychain that refuses the keys (new `crates/paguri_service/src/codes.rs`, `iam.rs`, `lib.rs`, `sessions.rs`, `integrations.rs`, `crates/paguri_service/tests/iam.rs`, FR-003, FR-004, SC-002, R5)
- [X] T010 [US2] The fields of AWS IAM User in Add and Edit as in `contracts/window.md`; the two key fields hidden, without a button to show them, and nothing can be copied from them. Edit Session in the menu and the bar for this kind. Window tests: create, each sentence below a field, edit with empty key fields, one of two filled, copy gives nothing, a refusal of the keychain appears in the form and what was typed stays (`crates/paguri_ui/src/session_form.rs`, `fields.rs`, `table.rs`, `action_bar.rs`, `tests.rs`, FR-001, FR-004, FR-007, FR-008)
- [X] T011 [US2] The dialog MFA code, following the snapshot, after a login that waits. Window tests: digits only and six at most, Confirm from six on, `Enter` and `Escape`, busy, refused once and twice with the field empty and focused, gone when the session starts (new `crates/paguri_ui/src/mfa_code.rs`, `lib.rs`, `window.rs`, `tests.rs`, FR-003, R5, R9)
- [X] T012 [US2] Renewal of a user with a device: event Code needed, once until the next code, and no dialog; Enter code asks and then renews the active sessions of this user; without it they stop at the end of their keys. Tests with the clock of the test: renewal, Enter code before and after the end, sleep past the end, a user without a device renews alone (`crates/paguri_service/src/lib.rs`, `codes.rs`, `sessions.rs`, `crates/paguri_service/tests/iam.rs`, SC-002, R5)
- [X] T013 [US2] Message and notification "needs a new MFA code" with Enter code, gone when a code was accepted; the messages for refused access keys and for a user without keys. Unit tests for the texts, window tests for the button (`crates/paguri_ui/src/messages.rs`, `notifications.rs`, `window.rs`, `tests.rs`, FR-003, R3, R5)

**Checkpoint**: an IAM User works for a day. Try it with the test account.

## Phase 4: User Story 1, assume a role (P1)

**Goal**: a role in another account starts in one step.

**Independent test**: create one that starts from a Single Sign-On session, start it; `aws sts get-caller-identity` names the role and the assumer is off.

- [X] T014 [US1] The place where a session waits is that of its assumer, asked in one function by start, renewal, the end of a login, logging out and a code; the chained sessions of an integration or address stop with its login. A logout or sync leaves them in the workspace. Tests with a source of the test: a chained session at each of these places, for an integration, an address and an IAM User (`crates/paguri_core/src/workspace.rs`, `crates/paguri_service/src/sessions.rs`, `integrations.rs`, `addresses.rs`, `codes.rs`, `crates/paguri_service/tests/iam.rs`, `tests/integrations.rs`, `tests/federated.rs`, FR-002, R2, R6)
- [X] T015 [US1] The source for a chained session: keys of the assumer from the whole source, then the role, with the session name of R7 when it is empty; also from the response of a SAML login. A refusal says whether it was the assumer or the role, and a login without the role of the assumer does not open the choice of roles. Tests: from each of the three kinds, active and not; the assumer's state and entry in the AWS files stay; the login or the code comes first; after a logout and a sync; an assumer that a sync removed; renewal; names of users that AWS does not accept, a long one and none (`crates/paguri_service/src/iam.rs`, `saml.rs`, `addresses.rs`, `lib.rs`, `sessions.rs`, `crates/paguri_service/tests/iam.rs`, `crates/paguri/src/main.rs`, FR-002, FR-005, SC-001, R2, R6, R7)
- [X] T016 [US1] The fields of AWS IAM Role Chained in Add and Edit as in `contracts/window.md`, with the searchable list of assumers; Edit Session in the menu and the bar for this kind. Window tests: create, each sentence below a field, no possible assumer, two with one name, an assumer that is gone, chained sessions not offered, hundreds of assumers found by typing (`crates/paguri_ui/src/session_form.rs`, `fields.rs`, `table.rs`, `action_bar.rs`, `tests.rs`, FR-001, FR-007, FR-008, R2)
- [X] T017 [US1] Create Chained Session in the menu after Change, not for a chained session; opens the form with the assumer filled in. Window tests by mouse and by keyboard; the tests that count menu entries follow (`crates/paguri_ui/src/table.rs`, `session_form.rs`, `tests.rs`, FR-001)
- [X] T018 [US1] The messages for a chain: the role refuses, with the sentence about MFA unless the assumer is an IAM User with a device; the assumer is refused; its login lacks the role; an assumer without a session is named by role and account. Unit tests for each text (`crates/paguri_ui/src/messages.rs`, `window.rs`, `tests.rs`, R3, R6)

**Checkpoint**: the P1 stories are complete.

## Phase 5: User Story 3, check and correct (P2)

**Goal**: a mistake is found before the session is needed.

**Independent test**: test a role that trusts the assumer and one that does not; the files stay as they are.

- [X] T019 [US3] The command Test session and the event Tested: keys for the draft with the typed or the kept access keys, thrown away; a login or a code that is needed is answered, not opened; a user with a device is tested without a code; a newer test or a closed form ends the older one. Tests: passed and refused for each kind, the workspace, the AWS files and the state of the sessions unchanged, no window of the browser and no code (`crates/paguri_service/src/lib.rs`, `iam.rs`, `sessions.rs`, `crates/paguri_service/tests/iam.rs`, `tests/federated.rs`, FR-006, R8)
- [X] T020 [US3] Test credentials in Edit with the results of `contracts/window.md`. Window tests: each result, gone when something is typed, Cancel while it runs, not in Add, wrong fields are named first (`crates/paguri_ui/src/session_form.rs`, `messages.rs`, `window.rs`, `tests.rs`, FR-006, R8)
- [X] T021 [US3] Deletion of an assumer, and of an integration, takes the chained sessions that start from it: "delete a session" and "delete an integration" of `data-model.md`; all stop first, the keychain entry goes before the session. The question names them, a long list scrolls. Unit, service and window tests, also for a keychain that refuses (`crates/paguri_core/src/workspace.rs`, `crates/paguri_service/src/sessions.rs`, `integrations.rs`, `crates/paguri_service/tests/iam.rs`, `tests/integrations.rs`, `crates/paguri_ui/src/window.rs`, `sidebar.rs`, `tests.rs`, FR-008, R2, R4)
- [X] T022 [US3] A test only: an active session of each kind is edited: a changed alias restarts nothing, anything else restarts it once, number and pin stay, an edited assumer leaves its chained sessions running. Correct what fails (`crates/paguri_service/tests/iam.rs`, FR-008)

**Checkpoint**: every story is complete.

## Phase 6: Close

- [X] T023 A test that nothing leaks: after create, start, code, renewal, test and each failure neither `workspace.json`, the AWS files, an event, a command in `Debug` nor an error holds the access keys, the key ID or the code; the credentials file holds only the temporary keys of active sessions (`crates/paguri_service/tests/iam.rs`, `tests/secrets.rs`, FR-004, SC-003)
- [X] T024 [P] `docs/ARCHITECTURE.md`: the use of `aws-sdk-sts`, the keychain entry of an IAM User, what is built so far and in which order. `README.md`: both kinds are there (`docs/ARCHITECTURE.md`, `README.md`)
- [ ] T025 The names of the errors from T001 against the mapping of T006; correct what differs, with its test (`crates/paguri_aws/src/iam.rs`, `crates/paguri_aws/tests/iam.rs`, `specs/007-chained-iam-sessions/research.md`, R3)
- [X] T026 [P] The samples: chained sessions from each kind, one without its assumer, an IAM User that asks for a code, tests that pass and fail (`crates/paguri_ui/examples/samples.rs`)
- [X] T027 Compare form, code dialog, messages and menu with `../shoal-design/paguri/exports/AddSession.png` and `SessionActions.png`; correct what differs, but for R9 (`crates/paguri_ui/src/`)
- [X] T028 The three gates of `CLAUDE.md` over the whole workspace (`Cargo.toml`)
- [ ] T029 By hand: the table "By hand" of the quickstart with the personal test account (SC-001 to SC-003). Write down the results, and what was not tried (`specs/007-chained-iam-sessions/quickstart.md`)
- [ ] T030 The gates in CI on the three systems. Needs a push, so ask first (`.github/workflows/ci.yml`)

## Dependencies

- T003 → T005 → T007. T006 needs T003 and T004; T005 needs T004.
- Story 2: T008 needs T005 and T006. T008 → T009 → T012 → T013. T010 needs T007 and T008. T011 needs T009.
- Story 1: T014 needs T009; T014 → T015 → T018. T016 needs T007, and T015 so that what it creates can start; T017 needs T002 and T016. Without an IAM User as assumer the story does not need story 2, but T014 and T015 are written for all three kinds at once.
- Story 3: T019 needs T015; T020 needs T002, T010, T016 and T019; T021 needs T015; T022 needs T008 and T015.
- T023 needs all of the service. T025 needs T001 and T006. T026 needs T020. T027 needs all of the window. T028 comes after all code. T001, T029 and T030 need a person.

## In parallel

- T002, T003 and T004. Then T005 beside T006.
- Story 2: T010 beside T009. Story 1: T018 beside T016. Story 3: T021 is apart from T019 in its subject, but both change `sessions.rs`.
- Close: T024 and T026.

## Strategy

1. Phases 1 to 3 are the smallest version that shows something: an IAM User with a code. Stop there and try it with the test account.
2. Phase 4 gives what most people need this feature for. The two together are the P1 stories.
3. Story 3, then the close.
