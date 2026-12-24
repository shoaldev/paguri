# Tasks: Tray and running in the background

**Input**: `specs/008-tray-background/` (`spec.md`, `plan.md`, `research.md`, `data-model.md`, `contracts/service.md`, `contracts/window.md`, `quickstart.md`)

**Tests**: part of the task that adds the behavior (`CLAUDE.md`): rules in `paguri_core` as unit tests, the service with paused time and the stand-in for AWS, second processes for one copy and for
signals, interaction as window tests in `crates/paguri_ui/src/tests.rs`. No test uses the network, the keychain, a tray, a display or `~/.aws`. Invented accounts only.

**Format**: `- [ ] T### [P?] [US?] description (paths)`. `[P]` = different files, no dependency on an unfinished task.
R1–R10 are the decisions in `research.md`. Every task leaves a workspace that builds and passes its tests. A dependency is added by the task that first uses it.

Stories 3 and 4 are built before story 1, as `plan.md` decides: all three are P1, they need no tray, and they help at once. Until T015 closing the window still quits.

**Decided on 2026-12-24**: T006 changes FR-011 of 002; the person agreed.

## Phase 1: Setup

- [ ] T001 By hand, by the person: the table "First" of the quickstart on the systems at hand, with `specs/001-platform-spikes/spike` for the tray and a throw-away change for quitting and signals. Answers go into `research.md`. Should be done before T010, T013 and T017; without it they follow what was read, and T025 checks them (`specs/008-tray-background/quickstart.md`, `research.md`, R2, R7, R8)
- [X] T002 [P] The three drawings of the icon in color, copied from `../shoal-design/paguri/screens/Tray.html` at `d9727a1`, card 3, as files, with their source named (new `crates/paguri_ui/assets/tray/`, `crates/paguri_ui/assets/README.md`, FR-002)

## Phase 2: Foundation

Nothing blocks every story: stories 3 and 4 change the service, and what stories 1 and 2 share is at the beginning of story 1.

## Phase 3: User Story 3, it just keeps working (P1)

**Goal**: sleep and a lost network stop no session that could go on.

**Independent test**: sleep past the end of the keys; take the network away and give it back. The window may stay open.

- [X] T003 [P] [US3] The pauses of `data-model.md` "Pauses between tries": without a network 5, 10, then 15 seconds; the others as they are. Unit tests (`crates/paguri_core/src/keys.rs`, R6)
- [X] T004 [US3] Waking: the command Woke, and the same from the look at the clock when it jumped by a minute or more in either direction. Failures and running renewals are forgotten, an answer to a forgotten one is dropped, and what is due or has ended is asked for at once. For one minute after that a failure that may pass stops no session. The window sends Woke from `App::on_system_wake`. Tests: sleep past the end with a network that comes after 20 seconds; the same with a busy AWS that stays busy, which stops the session after the minute; a renewal that hangs from before the sleep; a clock turned back by two hours; a small correction does nothing (`crates/paguri_service/src/lib.rs`, `sessions.rs`, `crates/paguri_service/tests/sessions.rs`, `crates/paguri_ui/src/lib.rs`, FR-004, SC-001, R5)
- [X] T005 [US3] An outage as in `data-model.md` "Outage": the events No network and Network back of `contracts/service.md`, in place of Failed for a renewal without a network. The minute is measured with Tokio's time, not with the clock. Tests: ten seconds say nothing; a minute says it once for five sessions, with the end of the first keys; back once; a second outage is said again; sleep during an outage; the last session is stopped; a start without a network fails as before (new `crates/paguri_service/src/outage.rs`, `lib.rs`, `sessions.rs`, `crates/paguri_service/tests/sessions.rs`, FR-005, R6)
- [X] T006 [US3] A session whose last try found no network stays active when its keys end, and tries on; other failures still end it. FR-011 and the states in 002 change in the same commit. Tests: hours without a network, then new keys within 30 seconds; Stop and quitting during it remove the entry; the test for growing pauses until the end uses a busy AWS instead. (`crates/paguri_service/src/sessions.rs`, `crates/paguri_service/tests/sessions.rs`, `specs/002-aws-files/spec.md`, `specs/002-aws-files/data-model.md`, R6)
- [X] T007 [US3] Reachable of `contracts/service.md` `paguri_aws`: an empty request to STS in a region, 5 seconds at most; the stand-in answers it. The source of federated sessions asks it before a browser without a window, also for the assumer of a chained session; "no network" then starts no browser. Tests: an outage never leads to Login needed and starts no browser; with a network everything of 012 is as before; a start without a network says so and opens no window (`crates/paguri_aws/src/lib.rs`, `stand_in.rs`, `crates/paguri_service/src/saml.rs`, `crates/paguri_service/tests/federated.rs`, `tests/common/mod.rs`, R6)
- [X] T008 [US3] The message No connection to AWS of `contracts/window.md`: stays until Network back, then goes; "no network, renewing" of 004 goes from the code and from its table. Unit tests for both texts, window tests for coming and going (`crates/paguri_ui/src/messages.rs`, `window.rs`, `tests.rs`, `specs/004-main-window/contracts/window.md`, FR-005, R6)

**Checkpoint**: sleep and a lost network are survived with the window open. Try it with the test account.

## Phase 4: User Story 4, leave nothing behind (P1)

**Goal**: however the app ends, its entries go, and no second copy touches them.

**Independent test**: quit, log out of the computer and shut it down, each with active sessions; start a second copy.

- [X] T009 [US4] The end does not wait for the keychain or AWS: `Runtime::shutdown_background` once the entries are gone. Test: a keychain call that never returns, and `Service::shut_down` returns with the credentials file clean (`crates/paguri_service/src/lib.rs`, `crates/paguri_service/tests/secrets.rs`, FR-006, R7)
- [X] T010 [US4] On macOS and Linux `SIGTERM`, `SIGINT` and `SIGHUP` do what Shut down does (`tokio` with `signal`); when the events end, the app quits. Tests on Unix with a second process: each signal with an active session leaves the file as it was, byte for byte; a window test that the end of the events quits (`Cargo.toml`, `crates/paguri_service/src/sessions.rs`, new `crates/paguri_service/tests/processes.rs`, `crates/paguri_ui/src/window.rs`, `tests.rs`, FR-006, SC-003, R7)
- [X] T011 [US4] One copy: claim and listen of `contracts/service.md`, with the lock, the socket and the ten seconds of R8; the command and the event Show; `interprocess` on every system. Tests with second processes: the second is told "shown" and the first hears it; two at once; the first is killed; the first is quitting; one that holds the lock and does not answer; a connection that says nothing or something else holds up nobody; the socket cannot be opened by others on Unix (`Cargo.toml`, `crates/paguri_service/Cargo.toml`, new `crates/paguri_service/src/instance.rs`, `lib.rs`, `sessions.rs`, new `crates/paguri_service/tests/instance.rs`, FR-007, R8)
- [X] T012 [US4] The program claims before the service starts, so that a second copy cleans up nothing; Shown ends it, no answer opens the window with the reason of `contracts/window.md`. Show brings the window to the front, as does `Application::on_reopen`. Window test for Show; a test that the entries of the first copy survive the start of a second (`crates/paguri/src/main.rs`, `crates/paguri_ui/src/lib.rs`, `window.rs`, `tests.rs`, `crates/paguri_service/tests/instance.rs`, FR-007, SC-003, R8)

**Checkpoint**: nothing is left behind, and one copy runs.

## Phase 5: User Story 1, switch without the window (P1)

**Goal**: the window can be closed, and the menu does the daily work.

**Independent test**: close the window and switch from the menu.

- [X] T013 [US1] `Background`: the one listener of R1, with the last snapshot, the notifications and their answers, and what takes them back; it hands every event to the window, which does not listen any more. The login page of AWS is opened by it, once for each code. Closing still quits. Every window test passes with only the harness changed; a new one that the page is opened once (new `crates/paguri_ui/src/background.rs`, `lib.rs`, `window.rs`, `notifications.rs`, `integration_form.rs`, `tests.rs`, R1)
- [X] T014 [US1] The app without a window, in the tests at first: opening it again with the last snapshot, size, place and sidebar; opening it by itself for the five cases of `contracts/window.md`, with the event that asks; the missed messages of `data-model.md` "Missed messages"; a click on a notification opens it. Window tests: each of the five cases, a renewal opens nothing, two failures about one session give one message, one whose login came is dropped, close and open during a login (`crates/paguri_ui/src/background.rs`, `window.rs`, `notifications.rs`, `messages.rs`, `tests.rs`, R1)
- [X] T015 [US1] Closing: `QuitMode::Explicit` with a service; with a tray the window goes, without one it is minimized and the person is told once ever, `data-model.md` `window.json.told_no_tray`. Asked at each closing, away from the main thread: on Linux over D-Bus with `zbus` 5, elsewhere always yes; the harness gives the answer. The close button that the bar draws on Linux asks too. Until T017 there is no tray, so the answer is no everywhere. Unit test for a `window.json` without the field, window tests for both answers, for "once", and for closing without a service (`Cargo.toml`, `crates/paguri_ui/Cargo.toml`, `crates/paguri_core/src/layout.rs`, new `crates/paguri_ui/src/tray.rs`, `background.rs`, `title_bar.rs`, `messages.rs`, `lib.rs`, `tests.rs`, FR-003, R3)
- [X] T016 [US1] What a login stopped: `data-model.md` `Snapshot.stopped`, for integrations, addresses and IAM users, with chained sessions at the place of their assumer; and the two groups of `data-model.md` "Menu of the tray" as a function. Tests: a session enters when its login or code ended it and leaves when it is started, deleted or its place is logged out or deleted; unit tests for the order, a session in both groups shown once, a pinned one that starts (`crates/paguri_service/src/lib.rs`, `sessions.rs`, `integrations.rs`, `addresses.rs`, `codes.rs`, `crates/paguri_service/tests/integrations.rs`, `tests/federated.rs`, `tests/iam.rs`, `crates/paguri_core/src/list.rs`, FR-001, R4)
- [X] T017 [US1] The tray with the menu of `contracts/window.md`: entries from the snapshot as a function without `tray-icon`, what each click does, `&` doubled, no separator for an empty group, Sync off without an integration, the label of Options on Windows; the thin part that makes the system menu on the main thread, anew when the entries change and after each click; the idle icon; a tray that cannot be made counts as none. Unit tests for the entries, window tests for each click with the window open and closed, also for a session whose login ended (`Cargo.toml`, `crates/paguri_ui/Cargo.toml`, `crates/paguri_ui/src/tray.rs`, `background.rs`, `window.rs`, `options.rs`, `tests.rs`, FR-001, R2, R4)
- [X] T018 [US1] Notifications for what fails or stops by itself, for the network and for the missing tray, while the window is closed or not in front; collected for a second and grouped as in R9; taken back with their reason. Window tests: one, three of one integration, two integrations, an IAM User, none with the window in front, back online (`crates/paguri_ui/src/notifications.rs`, `background.rs`, `messages.rs`, `tests.rs`, FR-005, FR-008, R9)

**Checkpoint**: the P1 stories are complete; the app can stay in the background for a day.

## Phase 6: User Story 2, see the state at a glance (P2)

**Goal**: the icon tells whether something runs or needs a login.

**Independent test**: go through the three states on each system.

- [X] T019 [US2] `data-model.md` `Snapshot.needs_login`: for a login that ended and stopped sessions, a login needed and a code needed; until the login or code is there, or the person logs out or deletes. Tests: each of the three, coming and going; a login that only ends soon is none; logging out on purpose is none (`crates/paguri_service/src/lib.rs`, `sessions.rs`, `integrations.rs`, `addresses.rs`, `codes.rs`, `crates/paguri_service/tests/integrations.rs`, `tests/federated.rs`, `tests/iam.rs`, FR-002, R4)
- [X] T020 [US2] The icon by `data-model.md` "Icon", drawn with the SVG renderer of GPUI, on macOS as a template; the tooltip of `contracts/window.md`. Unit tests: which state wins, the tooltips, the three drawings differ in shape alone, and the pixels have the right colors and are not multiplied by alpha (`crates/paguri_ui/src/tray.rs`, `assets.rs`, `background.rs`, `tests.rs`, FR-002, R2)

**Checkpoint**: every story is complete.

## Phase 7: Close

- [X] T021 [P] `docs/ARCHITECTURE.md`: the one listener in the data flow, `instance.lock` and `paguri.sock`, `signal`, `interprocess` on every system, tray and `zbus` in use, what is built so far. `README.md`: the app runs in the background (`docs/ARCHITECTURE.md`, `README.md`)
- [X] T022 [P] The samples with a tray, a lost network and a login that ends, each on demand (`crates/paguri_ui/examples/samples.rs`)
- [ ] T023 Compare menu, icon, messages and notifications with `../shoal-design/paguri/exports/Tray.png` and `States.png`, cards 2 and 3; correct what differs from `contracts/window.md` (`crates/paguri_ui/src/`)
- [X] T024 The three gates of `CLAUDE.md` over the whole workspace (`Cargo.toml`)
- [ ] T025 By hand, by the person: the table "By hand" of the quickstart with the personal test account, the 24 hours last (SC-001 to SC-003). Write down the results, and what was not tried, for each system (`specs/008-tray-background/quickstart.md`)
- [ ] T026 The gates in CI on the three systems. Needs a push, so ask first (`.github/workflows/ci.yml`)

## Dependencies

- Story 3: T003 → T004 → T005 → T006. T007 needs T005. T008 needs T005 and T006.
- Story 4: T009 → T010 → T011 → T012. It needs nothing of story 3, but both change `sessions.rs` and `lib.rs`.
- Story 1: T013 → T014 → T015 → T017 → T018. T013 needs T008, T010 and T012, which add what it moves. T017 needs T002 and T016. T016 needs only story 3.
- Story 2: T019 needs T016; T020 needs T002, T017 and T019. It cannot be shown without the tray of story 1.
- T021 needs all code; T022 needs T020; T023 needs T022; T024 comes after all code. T001, T025 and T026 need a person.

## In parallel

- T001, T002 and T003.
- Story 3: T007 beside T008. Story 4: none, the same files.
- Story 1: T016 beside T013 and T014. Story 2: none.
- Close: T021 and T022.

## Strategy

1. Phase 3 is the smallest version worth having: no session is lost to sleep. Stop there and try it.
2. Phase 4 with it can go to daily use, still with an open window.
3. Phase 5 makes it an app of the background; T013 is the riskiest step and changes no behavior on purpose.
4. Story 2, then the close.
