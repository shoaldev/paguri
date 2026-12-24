# Tasks: AWS Single Sign-On from the command line

**Input**: `specs/003-sso-login/` (`spec.md`, `plan.md`, `research.md`, `data-model.md`, `contracts/`, `quickstart.md`)

**Tests**: part of the task that adds the behavior (`CLAUDE.md`). No test uses the network or the system's keychain.

**Format**: `- [ ] T### [P?] [US?] description (paths)`. `[P]` = different files, no dependency on an unfinished task.

## Phase 1: Foundation

- [X] T001 The crate `paguri_aws` with its error and the client of a region, named Paguri; the stand-in behind a feature; tests that each kind of answer becomes the right error, without the text of AWS (`Cargo.toml`, `crates/paguri_aws/`, FR-002, FR-009)
- [X] T002 [P] `Integration` and its rules; in the workspace; the kind Single Sign-On with integration, account and role; tests (`crates/paguri_core/src/integration.rs`, `session.rs`, `workspace.rs`)
- [X] T003 [P] The keychain: a trait, the system's, long values in parts; tests for the parts (`crates/paguri_service/src/keychain.rs`, FR-006)
- [X] T004 The service: add an integration, integrations in the event, the workspace for the source of keys, `Error::kind`; tests that every error has its kind (`crates/paguri_service/src/lib.rs`, `sessions.rs`, `tests/`, FR-009)

## Phase 2: User Story 1 — Sign in and use a role (P1)

- [X] T005 [US1] Register, get the code, wait at the pace of AWS; tests for pending, slow down, a lost network and cancelling (`crates/paguri_aws/src/sign_in.rs`, `tests/sign_in.rs`, FR-001, FR-002, FR-003)
- [X] T006 [US1] Accounts and roles: pages, 5 at a time, slowed down, none; keys of a role; tests, also with 200 accounts (`crates/paguri_aws/src/portal.rs`, `tests/portal.rs`, FR-004, FR-005, SC-002)
- [X] T007 [US1] `Sso`: sign in, keep it, roles, keys, the source of keys; a test from the code to the credentials file (`crates/paguri_service/src/sso.rs`, `tests/sso.rs`, FR-005, FR-006)
- [X] T008 [US1] The developer command (`crates/paguri_service/examples/sso.rs`, FR-010)

## Phase 3: User Story 2 — Stay signed in (P2)

- [X] T009 [US2] Read the sign-in after a restart; extend it once for all who wait; use a valid one if extending fails for now; report the end; tests (`crates/paguri_aws/src/sign_in.rs`, `crates/paguri_service/src/sso.rs`, `tests/sso.rs`, FR-007)
- [X] T010 [US2] Sign out: at AWS and in the keychain; tests, also without a network (`crates/paguri_aws/src/portal.rs`, `crates/paguri_service/src/sso.rs`, `tests/sso.rs`, FR-008)

## Phase 4: User Story 3 — Understand what went wrong (P2)

- [X] T011 [US3] Denied, timed out, no portal, wrong region, wrong clock, no keychain; tests (`crates/paguri_aws/`, `crates/paguri_service/`, FR-009, SC-003)

## Phase 5: Close

- [X] T012 Made-up tokens and keys go through every failure, `Debug`, every event and `workspace.json`, and do not come out (`crates/paguri_aws/tests/`, `crates/paguri_service/tests/sso.rs`)
- [X] T013 `docs/ARCHITECTURE.md`, `README.md` and the contracts of 002 say what is there now
- [X] T014 The three gates here
- [ ] T015 By hand, with the personal test account: `quickstart.md`; the answer to SC-004 in `research.md`
- [ ] T016 The gates in CI on the three systems once the branch is pushed

## Dependencies

T001, T002 and T003 side by side, then T004. T005 and T006 need T001; T007 needs T002 to T006; T008 to T011 need T007.
