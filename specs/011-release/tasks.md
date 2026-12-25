# Tasks: First release

**Input**: `specs/011-release/` (`spec.md`, `plan.md`, `research.md`, `data-model.md`, `contracts/packages.md`, `contracts/command.md`, `quickstart.md`)

**Tests**: part of the task that adds the behavior (`CLAUDE.md`).

**Format**: `- [ ] T### [P?] [US?] description (paths)`. `[P]` = different files, no dependency on an unfinished task. R1–R9 are the decisions in `research.md`.

## Phase 1: Foundation

- [X] T001 Review of `main` and its findings, with a test for each that a test can show (`crates/paguri_service/src/instance.rs`, `browser.rs`, `crates/paguri_core/src/aws_files.rs`, `crates/paguri/src/main.rs`, FR-001, R7)
- [X] T002 [P] The name AWS in text instead of the logo; the identity `dev.shoal.Paguri` (`crates/paguri_ui/`, `crates/paguri/src/main.rs`, FR-006, R8)
- [X] T003 [P] `paguri --version`, as `contracts/command.md`, with a test (`crates/paguri/`)

## Phase 2: User Story 1, install it (P1)

**Goal**: a package for each system, made from a tag. **Independent test**: quickstart 3 and 5.

- [X] T004 [US1] Packages and their checks, as `contracts/packages.md` (`scripts/`, `assets/site/`, `assets/linux/`, `assets/windows/`, `crates/paguri/build.rs`, FR-002, R2, R3, R4)
- [X] T005 [US1] The release from a tag, with notes, and the site (`.github/workflows/`, `cliff.toml`, `scripts/release.sh`, FR-002, FR-003, R1)
- [X] T006 [US1] `paguri erase`, as `contracts/command.md`. Tests: everything of ours goes and nothing else, a locked keychain, twice, without `--yes` (`crates/paguri_service/src/erase.rs`, `crates/paguri/`, FR-005, R5)

## Phase 3: User Story 2, approve it (P1)

**Goal**: a company can decide. **Independent test**: give the page to someone who runs a cloud.

- [X] T007 [US2] The security page (`SECURITY.md`, `README.md`, FR-001, FR-005)
- [X] T008 [P] [US2] Scripts and dependencies are checked by CI (`.github/workflows/ci.yml`, `deny.toml`, R7)

## Phase 4: User Story 3, know about new versions (P2)

**Goal**: told once, with a link. **Independent test**: quickstart 3.

- [X] T009 [US3] Ask GitHub, as `contracts/command.md` "Request to GitHub". Tests: what is sent, refused, no list, no network (`crates/paguri_aws/src/releases.rs`, FR-004, R6)
- [X] T010 [US3] When to ask and what to tell: `data-model.md` `Workspace.look_for_versions`, `Workspace.told_version`, `Snapshot.newer`. Tests: once, after a restart, after a failure, turned off (`crates/paguri_core/src/workspace.rs`, `crates/paguri_service/src/updates.rs`, FR-004, R6)
- [X] T011 [US3] The message and the option, with window tests (`crates/paguri_ui/src/`)

## Phase 5: Finish

- [X] T012 Documents (`docs/ARCHITECTURE.md`, `CONTRIBUTING.md`, `README.md`)
- [X] T013 All gates, and CI on the three systems
- [X] T014 Quickstart 1, by the owner: the keys
- [X] T018 Quickstart 2, by the owner: the public repository, Pages, private reports
- [X] T015 Quickstart 4: the first alpha, `v0.1.0-alpha.1` on 2026-12-25
- [ ] T016 Quickstart 5: clean computers (SC-001)
- [ ] T017 Someone who runs the cloud of a company reads `SECURITY.md` (SC-003)

**Before the first stable version**, not part of the alpha: a review by someone outside (FR-001), Developer ID with notarization and a certificate for Windows (FR-002), finding 2 of R7, the license texts of the libraries.

## Order

T001 to T003 first; then the stories, which do not need each other. T014 and T018 before T015 before T016.
