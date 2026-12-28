# Tasks: Automatic updates

**Input**: `specs/014-auto-update/`

**Tests**: part of the task that adds the behavior (`CLAUDE.md`).

- [X] T001 The skipped and the failed version, as `data-model.md` (`crates/paguri_core/src/workspace.rs`, FR-007)
- [X] T002 [P] Names of the files of a release, and a download. Tests: redirects, not `https`, too big, cut off (`crates/paguri_aws/src/releases.rs`, FR-006, R1)
- [X] T003 [P] [US2] Signature, comment, list and hash. Tests: each that can be wrong (`crates/paguri_service/src/updates/verify.rs`, FR-003, R2)
- [X] T004 [US1] Which installs, unpacking, the helper. Tests: each place, a refused rename, a new version that fails, ends, runs on, says another version (`crates/paguri_service/src/updates/install.rs`, `crates/paguri/src/main.rs`, FR-001, FR-004, R3)
- [X] T005 [US1] Look, download, ready, restart, quit, and the choices of the person. Tests: each stage and choice, also after a restart (`crates/paguri_service/src/updates.rs`, FR-002, FR-005, R4)
- [X] T006 [US1] [US3] The message, the question and Options, with window tests (`crates/paguri_ui/src/`)
- [X] T007 Documents (`SECURITY.md`, `README.md`, `docs/ARCHITECTURE.md`, 011, FR-008)
- [X] T008 All gates
- [ ] T009 Quickstart 2, by the owner: from one published version to the next, on macOS and Linux
