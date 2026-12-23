# Tasks: Platform spikes

**Input**: `specs/001-platform-spikes/` (`spec.md`, `plan.md`, `research.md`, `quickstart.md`)

**Tests**: none; the programs are run by hand and thrown away.

**Format**: `- [ ] T### [P?] [US?] description (paths)`. `[P]` = different files, no dependency on an unfinished task.

## Phase 1: Setup

- [ ] T001 Create the package with an empty `[workspace]` table and the dependencies of `plan.md` (`spike/Cargo.toml`); it builds on macOS, Windows and Linux
  - Open: builds on macOS and Linux; Windows not tried
- [X] T002 [P] Create the results file with a table per question and the columns macOS, Windows, GNOME, KDE, all “not tried” (`spike/results.md`)

## Phase 2: User Story 2 — The tray beside the window (P1)

First, because it is the most likely to fail.

- [X] T003 [US2] A window and a tray icon with a menu of three entries, Show and Quit; closing the window keeps the app running (`spike/src/bin/tray.rs`)
- [X] T004 [US2] Change the menu and the icon while the app runs, from a timer (`spike/src/bin/tray.rs`)
- [X] T005 [US2] On Linux, find out whether anything shows tray icons, and print it (`spike/src/bin/tray.rs`)
- [ ] T006 [US2] Run it on the four desktops and fill in the results (`spike/results.md`)
  - Open: macOS, GNOME and KDE done; Windows could not be checked yet
- [ ] T007 [US2] Only where T006 fails: try the tray in a process of its own, joined by a socket, and write down the result
  - Open: not needed on macOS and Linux; decided when T006 is done

**Checkpoint**: every desktop has a tray that works, a workaround, or a decision to leave it out.

## Phase 3: User Story 1 — The interface (P1)

- [X] T008 [P] [US1] A table of 200 rows with hover and selection, a text field and a dialog (`spike/src/bin/window.rs`)
- [X] T009 [US1] A call of two seconds on a Tokio thread that updates a row when it ends (`spike/src/bin/window.rs`, FR-004)
- [ ] T010 [US1] Run it on the four desktops: scrolling, Vietnamese input with the usual input methods, focus of the dialog, start time and memory (`spike/results.md`)
  - Open: macOS done; Windows and Linux with a GPU could not be checked yet; see the end of `spike/results.md`

## Phase 4: User Story 3 — The keychain (P2)

- [X] T011 [P] [US3] Store, read and delete a value of 8 KB, split on Windows (`spike/src/bin/keychain.rs`)
- [ ] T012 [US3] Run it on the four desktops, also with a locked keychain and, on Linux, with no Secret Service (`spike/results.md`)
  - Open: macOS and GNOME done; Windows and KDE could not be checked yet

## Phase 5: Close

- [ ] T013 Update the dependencies, and the notes on them, where a result changes a choice (`docs/ARCHITECTURE.md`, FR-005)
  - Open: done for the results so far; again after Windows
- [ ] T014 Update the specs that depend on a result: `004`, and `008` for each desktop without a tray
  - Open: no change needed so far; again after Windows

## Dependencies

T001 before everything. The three stories do not depend on each other. T013 and T014 last.
