# Tasks: IAM Role Federated

**Input**: `specs/012-iam-role-federated/` (`spec.md`, `plan.md`, `research.md`, `data-model.md`, `contracts/service.md`,
`contracts/window.md`, `quickstart.md`, `spike/`)

**Tests**: part of the task that adds the behavior (`CLAUDE.md`, FR-017): rules in `paguri_core` as unit tests, STS in
`crates/paguri_aws/tests/saml.rs` with the stand-in for AWS, commands in `crates/paguri_service/tests/federated.rs` with stand-ins for
browser and AWS, interaction as window tests in `crates/paguri_ui/src/tests.rs`. No test uses the network, the keychain, a
display or `~/.aws`; the one with a real browser is `#[ignore]`d and uses a page of its own. Invented accounts only.

**Format**: `- [ ] T### [P?] [US?] description (paths)`. `[P]` = different files, no dependency on an unfinished task.
R1–R13 are the decisions in `research.md`. Every task leaves a workspace that builds and passes its tests.

## Phase 1: Setup

- [X] T001 (done in Paguri itself in place of `login.py`) By hand, by the person: `python3 login.py plain https://…` with a SAML app of one's own, never a company's; write the result down. Does not hold up phase 2, but should be done before T009: if it fails, R1 is decided again (`specs/012-iam-role-federated/spike/results.md`, R1, R3)
- [X] T002 [P] The icon `browser`, the only new one that the screens use, copied unchanged from `../shoal-design/paguri/icons` at `d9727a1` and named; the color cyan of the provider (`crates/paguri_ui/assets/icons/`, `crates/paguri_ui/src/assets.rs`, `theme.rs`)

## Phase 2: Foundation

- [X] T003 [P] The login address with the rules of `data-model.md` `Login address.id`, `Login address.url` and `Login address.logged_in`, kept in the workspace; a file without the list opens with an empty one, the version stays 1. Unit tests for good and wrong addresses and the round trip (new `crates/paguri_core/src/address.rs`, `workspace.rs`, `lib.rs`, R11)
- [X] T004 The session kind with the rules of `data-model.md` `Session, kind federated.address`, `Session, kind federated.role_arn` and `Session, kind federated.provider_arn`: checked when added and changed, spaces around pasted values dropped, different accounts an error; the form names the account (T016). The table shows role and type. Every `match` on the kind compiles. Unit tests for each rule, a role with a path, China and GovCloud refused (`crates/paguri_core/src/session.rs`, `list.rs`, `workspace.rs`, `crates/paguri_service/src/sso.rs`, `crates/paguri_ui/src/table.rs`, `window.rs`, FR-002)
- [X] T005 [P] The login response: from the form to the pairs of role and provider, in either order; none for an encrypted one or one without the attribute; a DTD, wrong base64 and wrong XML give an error without any of the text. In a `secrecy` type, without its content in `Debug`. Adds `roxmltree`, `base64` and `form_urlencoded` to `[workspace.dependencies]` (new `crates/paguri_aws/src/saml.rs`, `lib.rs`, `Cargo.toml`, `crates/paguri_aws/Cargo.toml`, FR-014, R8)
- [X] T006 Keys with SAML: role, provider, one hour, region of the session, no credentials; takes the response by value. Errors of its own for refused, too old and region not switched on. Adds `aws-sdk-sts`. Tests with the stand-in: the request, the end that AWS answers, each error of R9, nothing of the response in an error (`crates/paguri_aws/src/saml.rs`, `lib.rs`, new `crates/paguri_aws/tests/saml.rs`, FR-008, R9)

**Checkpoint**: sessions can be kept and keys be had from a response.

## Phase 3: User Story 1, follow the company's Leapp guide (P1)

**Goal**: the values of the guide in the form, a login in a small window, an active session.

**Independent test**: from an empty app with a test login page: the form, Start, log in, Continue; `aws sts get-caller-identity` names account and role.

- [X] T007 [P] [US1] The changes "add a federated session" and "edit a federated session" of `data-model.md`: new address and profile in the same saved change, one that exists is used; a wrong field changes nothing. Unit tests (`crates/paguri_core/src/workspace.rs`, FR-001, FR-003, R10)
- [X] T008 [P] [US1] Find the browser: the default one if it fits, else in the order of R5; "no browser" if there is none. What the three systems answer is read by functions without side effects, with unit tests for each system, also for answers that are not understood (new `crates/paguri_service/src/browser.rs`, `lib.rs`, FR-004, R5)
- [X] T009 [US1] Start the browser as in `contracts/service.md` `Browser`. `open`: the small window, tells when the process ends, a second call for the same folder shows it in front. `response`: without a window, over the pipe, only a POST to a SAML address of AWS, which is dropped. Ended politely, by force after ten seconds, also when the call is dropped. Folder readable only by the user, with the name of its browser in it; another browser makes it anew. On Windows with `interprocess`. Unit tests for the messages, split and long ones, and for the addresses that count; one ignored test with a real browser and a page of its own: window, response, cookie that ends with the browser, no process left (`crates/paguri_service/src/browser.rs`, new `crates/paguri_service/tests/browser.rs`, `Cargo.toml`, `crates/paguri_service/Cargo.toml`, FR-004 to FR-007, FR-012, R1 to R5)
- [X] T010 [US1] Login and keys of an address: window or not as in R6, one browser for each address at a time, one response used once. The browser comes from outside. Commands Add and Edit federated session, Continue login, Show the login window; Start and Cancel login for an address, in the one queue of logins that 005 has; the snapshot with addresses and whose login waits. The source of keys is chosen by the kind of session. Tests: first start, Continue, the browser ended by the person with and without a login, Continue without a login, Cancel, a start behind a Single Sign-On login, an edited session restarts, a changed alias does not; `logged_in` is kept (new `crates/paguri_service/src/saml.rs`, new `addresses.rs`, `lib.rs`, `integrations.rs`, `sessions.rs`, new `crates/paguri_service/tests/federated.rs`, `crates/paguri/src/main.rs`, FR-001, FR-008, FR-012, R2, R6, R7)
- [X] T011 [US1] The form for Add and Edit as in `contracts/window.md`: + in the top bar, Edit in the menu and the bar for federated sessions. Built so that 007 can add access methods, without a frame for them now. Window tests: add with new and with existing profile and address, edit filled in, `Enter` and `Escape`, only the keyboard, what the service refuses appears in the form (new `crates/paguri_ui/src/session_form.rs`, `fields.rs`, `title_bar.rs`, `table.rs`, `action_bar.rs`, `window.rs`, `lib.rs`, `tests.rs`, FR-001 to FR-003, R10)
- [X] T012 [US1] The waiting dialog with Continue, Show the window and Cancel, busy after Continue, beside the one of 005 in `follow_login`. Window tests: each button, it goes when the session is active, `Escape` cancels, a start without a window shows none (new `crates/paguri_ui/src/login_window.rs`, `integration_form.rs`, `window.rs`, `tests.rs`, FR-012, R2)

**Checkpoint**: the first version that can be used by hand. Try it with the test account.

## Phase 4: User Story 2, keep working (P1)

**Goal**: one login lasts until the company asks again.

**Independent test**: let the keys end while the login is valid; then end the login at the company.

- [X] T013 [US2] Renewal and starts without a window: 15 seconds, the pauses of 002 between tries; several sessions of one address share one login and never open two windows; one that fails right after a login gives a message. Tests with the clock of the test: renewal, two starts at once, a second start, sleep past the end, a browser that ends in the middle (`crates/paguri_service/src/addresses.rs`, `sessions.rs`, `crates/paguri_service/tests/federated.rs`, FR-010, FR-011, R3, R6, R7)
- [X] T014 [US2] Event Login needed after the second failure in a row, once until the next login, and no window; command Log in to address: renews the active sessions and starts again those that stopped because of it. Tests: one failure says nothing, the session goes on until its keys end, Log in before and after that end (`crates/paguri_service/src/lib.rs`, `addresses.rs`, `integrations.rs`, `sessions.rs`, `crates/paguri_service/tests/federated.rs`, FR-010, R6)
- [X] T015 [US2] Notification and message "Your company wants you to log in again" with Log in; it goes when the login worked. Window tests (`crates/paguri_ui/src/messages.rs`, `notifications.rs`, `window.rs`, `tests.rs`, FR-010)

**Checkpoint**: usable for a working day.

## Phase 5: User Story 3, find the mistake (P1)

**Goal**: each usual mistake has its own sentence.

**Independent test**: make each mistake against the test login page.

- [X] T016 [US3] The form says what is wrong below each field, the two accounts as soon as both are complete; the first wrong field gets the focus. Window tests for each sentence of `contracts/window.md` (`crates/paguri_ui/src/session_form.rs`, `tests.rs`, FR-002, FR-016)
- [X] T017 [US3] Event Choose role when the response has roles but not that of the session, compared with role and provider; a response without readable roles is used as it is; one that is readable and has no role gives the message. Command Use role saves and starts. Tests, also for a session that went meanwhile, and during a renewal (`crates/paguri_service/src/lib.rs`, `addresses.rs`, `sessions.rs`, `crates/paguri_service/tests/federated.rs`, FR-009, R7, R8)
- [X] T018 [US3] The dialog Choose another role. Window tests: choose with the mouse and the arrow keys, Cancel, a long list scrolls (new `crates/paguri_ui/src/choose_role.rs`, `window.rs`, `lib.rs`, `tests.rs`, FR-009)
- [X] T019 [US3] The messages: no browser, refused, too old, region, not finished, window still open. Unit tests for each text (`crates/paguri_ui/src/messages.rs`, `crates/paguri_service/src/lib.rs`, FR-007, FR-016, SC-004)

**Checkpoint**: the P1 stories are complete.

## Phase 6: User Story 4, take over from Leapp (P2)

**Goal**: a profile that Leapp left is taken over with the question of 006.

**Independent test**: an entry with the same name in the file, start.

- [X] T020 [US4] A test only: a foreign entry, first start of a federated session: login, then the question; Replace makes it active without a second window, the copy has the old entry; Cancel leaves the file as it is. Correct what fails (`crates/paguri_service/tests/federated.rs`, FR-015)

## Phase 7: User Story 5, manage login addresses (P3)

**Goal**: a login does not stay for ever.

**Independent test**: use the IdP Url tab for each.

- [X] T021 [P] [US5] The changes "add an address", "edit an address" and "delete an address" of `data-model.md`; one in use is refused with the names of its sessions. Unit tests (`crates/paguri_core/src/workspace.rs`, `address.rs`, FR-013, R11)
- [X] T022 [US5] The commands for them and Log out of address: sessions stop, a running browser ends, then the folder is deleted, only the one of this address; a folder that cannot be deleted is said, and the address does not count as logged out. An edited address loses its login. Tests, also during a login and a renewal (`crates/paguri_service/src/lib.rs`, `addresses.rs`, `sessions.rs`, `crates/paguri_service/tests/federated.rs`, FR-013, R4, R11)
- [X] T023 [US5] The tab IdP Url between General and Profiles as in `contracts/window.md`. Window tests: add, edit, wrong and used address, delete, refusal with names, log out with and without active sessions, only the keyboard (`crates/paguri_ui/src/options.rs`, `tests.rs`, FR-013)

## Phase 8: Close

- [X] T024 A test that nothing leaks: after login, renewal and each failure neither `workspace.json`, the AWS files, an event nor an error holds the response or a name from it (`crates/paguri_service/tests/federated.rs`, FR-014, SC-005)
- [X] T025 [P] The samples: federated sessions, an address logged in and one logged out, a stand-in for the browser, a login without the role (`crates/paguri_ui/examples/samples.rs`)
- [X] T026 [P] `README.md`: IAM Role Federated is there; which browsers; a login needs Continue (`README.md`)
- [X] T027 The three gates of `CLAUDE.md` over the whole workspace, and the ignored test with the real browser (`Cargo.toml`)
- [X] T028 Compare the dialogs, drawn off screen, with `../shoal-design/paguri/exports/Federated.png` and `AddSession.png` cards 3 and 4; correct what differs, but for Continue (R1), the fixed access method and Test credentials (R10) (`crates/paguri_ui/src/`)
- [X] T031 The window closes by itself when a login is on its way to AWS; Continue stays. Behind a proxy of the system, or after a mistake, it waits for Continue. Tests without a browser (new `crates/paguri_service/src/tunnel.rs`, `browser.rs`, `addresses.rs`, `crates/paguri_service/tests/federated.rs`, `crates/paguri_ui/src/login_window.rs`, FR-012, R13)
- [ ] T029 By hand: the table of `specs/012-iam-role-federated/quickstart.md` with the personal test account (SC-001 to SC-005). Write down the results, and what was not tried
- [ ] T030 The gates in CI on the three systems, and T009 once on Windows and Linux with a browser. Needs a push, so ask first (`.github/workflows/ci.yml`)

## Dependencies

- T003 → T004 → T007. T005 → T006. T010 needs T006, T007 and T009; T009 needs T008.
- Story 1: T010 → T011 → T012; T011 and T012 need T002.
- Story 2: T013 → T014 → T015, after T010 and T012.
- Story 3: T016 needs T011; T017 needs T013; T018 needs T017; T019 needs T010.
- Story 4 needs T010. Story 5: T021 needs T003 and T004; T021 → T022 → T023; T022 needs T013.
- T024 needs all of the service. T025 needs T018 and T023. T027 comes after all code, T028 before its last run. T001, T029 and T030 need a person.

## In parallel

- T002, T003 and T005.
- Story 1: T007 and T008.
- Story 2: none; its tasks build on each other. Story 3: T016 beside T017.
- Story 5: T021 beside story 2 or 3. Close: T025 and T026.

## Strategy

1. Phases 1 to 3 are the smallest version that shows something. Stop there and log in with the test account.
2. For daily use stories 2 and 3 are needed too: without them a login each hour, and no hint at a mistake.
3. Story 4 is one test. Then story 5 and the close.
