# Tasks: Main window

**Input**: `specs/004-main-window/` (`spec.md`, `plan.md`, `research.md`, `data-model.md`, `contracts/window.md`, `quickstart.md`)

**Tests**: part of the task that adds the behavior (`CLAUDE.md`): rules in `paguri_core` as unit tests, interaction as window
tests in `crates/paguri_ui/src/tests.rs`. No test uses the network, the keychain, a display or `~/.aws`.

**Format**: `- [ ] T### [P?] [US?] description (paths)`. `[P]` = different files, no dependency on an unfinished task.
R1–R14 are the decisions in `research.md`.

## Phase 1: Setup

- [X] T001 The crates `paguri_ui` and `paguri` with an empty window that opens and quits when it is closed; `gpui-kit` 0.13 in `[workspace.dependencies]`, its feature `test-support` for tests only; `Cargo.lock` with `gpui-fast` 0.1.22 (R14); one window test that draws a frame (`Cargo.toml`, `Cargo.lock`, `crates/paguri_ui/Cargo.toml`, `crates/paguri_ui/src/lib.rs`, `crates/paguri_ui/src/tests.rs`, `crates/paguri/Cargo.toml`, `crates/paguri/src/main.rs`)
- [X] T002 CI installs the Linux libraries of GPUI, the list that Coris uses (`.github/workflows/ci.yml`)
- [ ] T003 **Gate**: the empty window builds and its test passes in CI on macOS, Linux and Windows. Needs a push, so ask first. **Open**: not pushed yet; the work went on without it, so Windows and Linux are not known to build. If one fails, write what fails into `research.md` R14 (`specs/004-main-window/research.md`)

## Phase 2: Foundation

- [X] T004 [P] Which rows are shown: section, search, sort, active first, as in `data-model.md`, Rows, with the window fields `section`, `search` and `sort` as input; the next sort after a click; unit tests, also for case, several words, Vietnamese, two sessions with one alias, and no role (`crates/paguri_core/src/list.rs`, `lib.rs`, FR-002, FR-005)
- [X] T005 [P] `window.json`: read and replace, and whether a place fits a display; `data-model.md` `Layout.x`, `Layout.y`, `Layout.width`, `Layout.height`, `Layout.mode`, `Layout.display`, `Layout.sidebar`; unit tests, also for a missing and a broken file (`crates/paguri_core/src/layout.rs`, `lib.rs`, FR-008, R10)
- [X] T006 [P] Icons, AWS logo and mark copied unchanged from `../paguri-design` at `5d8fe10`; Inter Regular, Medium, SemiBold and JetBrains Mono Regular from the releases of their projects; the licenses beside them (`crates/paguri_ui/assets/`, R11)
- [X] T007 Colors, sizes and fonts of the design, also as the theme of the components; assets by name, with the design's icons for those the components ask for; a test that every named icon and every replaced one loads (`crates/paguri_ui/src/theme.rs`, `assets.rs`, R9, R11)
- [X] T008 `run` and the view: takes the started service, listens, keeps the last snapshot; `QuitMode::LastWindowClosed`, and `Service::shut_down` in the callback of `on_app_quit`; a window test that a change in the service reaches the view (`crates/paguri_ui/src/lib.rs`, `window.rs`, `tests.rs`, FR-009, R5)
- [X] T009 The example with 10, any number of, or no samples: workspace and AWS files in `target/paguri-samples`, written with one change; made-up keys after a second; "Data Platform" refused (`crates/paguri_ui/examples/samples.rs`, `crates/paguri_ui/Cargo.toml`, R12)

## Phase 3: User Story 1 — See and start sessions (P1) 🎯 MVP

**Goal**: all sessions in one table, started and stopped by mouse.

**Independent test**: `samples`: start and stop by double-click, icon, menu and bar; the active one is at the top with a green dot.

- [X] T010 [US1] The table on `DataTable`: columns, rows of 42 px, header of 34 px, icon and dot that stay in place, provider pills, "…" with a tooltip for long text; the three states of `data-model.md`, What a row shows; tests for the order and each state (`crates/paguri_ui/src/table.rs`, `window.rs`, `tests.rs`, FR-001, FR-002, R1)
- [X] T011 [US1] Selection by session id, `data-model.md` window field `selected`; start and stop by double-click and by icon, where a double-click counts once; tests: the row moves to the top and stays selected, a deleted one is not selected, two sessions with one alias, a pending one stops (`crates/paguri_ui/src/table.rs`, `window.rs`, `tests.rs`, FR-003, R1, R4)
- [X] T012 [US1] The bar at the bottom while a session is selected: Start or Stop Session and Delete; the entries of 006 and 010 drawn, disabled; tests (`crates/paguri_ui/src/action_bar.rs`, `window.rs`, `tests.rs`, FR-003, R6)
- [X] T013 [US1] The menu of a row by right-click, which selects the row: Start or Stop and Delete, nothing of later specs; the question before Delete; tests, also that Cancel deletes nothing (`crates/paguri_ui/src/table.rs`, `window.rs`, `tests.rs`, FR-003, FR-004, R2, R6)

## Phase 4: User Story 2 — Find a session (P1)

**Goal**: one of hundreds of roles by typing, sorting or a pin.

**Independent test**: `samples -- 500`: search by alias, role, profile and region; sort; pin.

- [X] T014 [US2] The top bar: mark, name, search field, the entries of 005–010 disabled, buttons of the system as in R9 on each system; typing filters; Escape clears; nothing found says so and offers Clear search; tests for the four fields, no match, and a selection that is filtered out (`crates/paguri_ui/src/title_bar.rs`, `window.rs`, `table.rs`, `tests.rs`, FR-001, FR-005)
- [X] T015 [US2] Column names that sort: ascending, descending, none, with an arrow; tests, also that active ones stay on top (`crates/paguri_ui/src/table.rs`, `tests.rs`, FR-002, R3)
- [X] T016 [US2] The sidebar: All Sessions, Pinned, the integrations, Saved segments; hide and show; Add Integration and the arrow disabled; tests (`crates/paguri_ui/src/sidebar.rs`, `title_bar.rs`, `window.rs`, `tests.rs`, FR-006, R6, R9)
- [X] T017 [US2] Pin and unpin in bar and menu; the text when nothing is pinned; tests, also that an active session goes on (`crates/paguri_ui/src/action_bar.rs`, `table.rs`, `window.rs`, `tests.rs`, FR-006)

## Phase 5: User Story 3 — First run (P2)

**Goal**: an empty app says what to do.

**Independent test**: `samples -- 0` beside `States.png`, card 1.

- [X] T018 [US3] Without sessions: mark, text and the two buttons, disabled until 005 and 007; no table and no bar; the same place shows why the service did not start, without the buttons; tests for both (`crates/paguri_ui/src/window.rs`, `lib.rs`, `tests.rs`, R6, R13)

## Phase 6: User Story 4 — Only the keyboard (P2)

**Goal**: stories 1 and 2 without a mouse.

**Independent test**: repeat them with the keys of `contracts/window.md`.

- [X] T019 [US4] The keys of the table: Enter, Escape, menu key and Shift F10 at the selected row; the focus goes back after the menu and the question; tests that start, stop, pin and delete by keyboard (`crates/paguri_ui/src/table.rs`, `window.rs`, `tests.rs`, FR-003, R1, R2)
- [X] T020 [US4] Tab order, a visible ring on every stop, disabled entries skipped; Ctrl F or ⌘F, Enter and Down from the search to the first row; quit; a test that goes through all stops and does story 2 (`crates/paguri_ui/src/window.rs`, `title_bar.rs`, `sidebar.rs`, `action_bar.rs`, `tests.rs`, SC-003)

## Phase 7: Failures, layout, program

- [X] T021 [P] From a failure to its title, text and kind, for each line of `contracts/window.md`, Messages; unit tests for every `Kind`, starting and renewing, and the profile that is there already (`crates/paguri_ui/src/messages.rs`, FR-007, R7, R8)
- [X] T022 Messages at the bottom right with a close button that is always visible and reached by Tab; tests: an error stays, a warning leaves, a new one about the same session replaces the old, and the question of 002 sends no agreement (`crates/paguri_ui/src/window.rs`, `messages.rs`, `tests.rs`, FR-007, R7, R8)
- [X] T023 Keep and restore the layout: half a second after a change and on closing; centered when the display is gone; smallest size 880 × 430; tests for the sidebar and a place that does not fit (`crates/paguri_ui/src/lib.rs`, `window.rs`, `tests.rs`, FR-008, R10)
- [X] T024 The program: folder and keychain name, others in a debug build; the AWS files; `Sso` as the source of keys; hands the service or its error to `run`; tests for the folder on each system (`crates/paguri/src/main.rs`, `Cargo.toml`, R13)

## Phase 8: Close

- [X] T025 `docs/ARCHITECTURE.md` (`gpui-kit` in use, fonts, `window.json`, the example), `README.md` (there is a program; what Linux needs to build it)
- [X] T026 The three gates of `CLAUDE.md` here, over the whole workspace (`Cargo.toml`)
- [X] T027 Compare `samples` with `../paguri-design/exports/Main.png` and `States.png`, card 1, and correct what differs (`crates/paguri_ui/src/`, SC-002)
- [ ] T028 By hand, on macOS, Windows and Linux: the table of `specs/004-main-window/quickstart.md`, with 500 samples in a release build (SC-001); write down the results, and what was not tried
- [ ] T029 The gates in CI on the three systems (`.github/workflows/ci.yml`)

## Dependencies

- T001 → T002 → T003. T004, T005 and T006 can begin while CI runs; T007 needs T001 and T006; T008 needs T001; T009 needs T008.
- Story 1 needs T004, T007, T008. Story 2 needs T010, and T017 also T012 and T013. Story 3 needs T008 and T007 only. Story 4
  needs stories 1 and 2.
- T021 needs T001; T022 needs T008 and T021; T023 needs T005 and T016; T024 needs T008 and T018.
- T025 to T029 come last. T027 and T028 need a display and a person's eyes.

## In parallel

- Foundation: T004, T005, T006.
- During stories 1 to 4: T021, which touches nothing else.
- Within a story little: the tasks share `window.rs` and `tests.rs`.

## Strategy

1. Phases 1 to 3 give the first thing to look at: samples that start and stop. Stop there and look at it.
2. Story 2, then 3 and 4. Each leaves a window that works.
3. Phase 7 before anyone uses it with a real account: until then a failure is silent.
