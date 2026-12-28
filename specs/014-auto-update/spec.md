# Feature Specification: Automatic updates

**Feature Branch**: `feat/014-auto-update` (CONTRIBUTING.md, Branches)

**Created**: 2026-12-28

**Status**: Implemented, but for what `tasks.md` leaves open

**Input**: User description: Make the automatic update mechanism like the one of Coris.

**Design reference**: none; `../shoal-design/paguri` draws no updates. The message and the part "Updates" of Options (011) are used.

**Replaces in part**: 011, "Update by itself? no" and "Installing updates" in its Out of Scope, for macOS and Linux.

## Clarifications

### Session 2026-12-28

- Q: Like Coris? → A: its spec 045: look, download in the background, check the signature, put in place on "Restart to update" or when the person quits, take back a version that does not start.
- Q: Which installs? → A: as in Coris, `Paguri.app` on macOS and the folder `paguri.app` on Linux, in a folder that the person can write to. Everything else, also Windows, is only told, as in 011.
- Q: What is different from Coris? → A: it looks once a day, as 011 promises, not every 6 hours. Messages and Options are those of Paguri: no banner, no percentage, no reminder after 24 hours. A download that was not put in place is not kept for the next start; it is fetched again.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A new version arrives by itself (Priority: P1)

**Why this priority**: security fixes have to reach people.

**Independent Test**: a made-up GitHub with a version signed by a test key.

**Acceptance Scenarios**:

1. **Given** "Install updates automatically" is on, **When** the daily look finds a newer version, **Then** it is downloaded and checked in the background, and the window says once that it is ready, with "Restart to update"
2. **Given** it is ready and sessions are active, **When** the person chooses "Restart to update", **Then** Paguri names the sessions that stop and asks; without such sessions it does not ask
3. **Given** the person agreed, **When** Paguri has ended, **Then** the new version is put in place and starts
4. **Given** it is ready and the option is on, **When** the person quits, **Then** it is put in place, and the next start is the new version

### User Story 2 - Nothing unchecked is ever run (Priority: P1)

**Why this priority**: Paguri hands out keys to AWS.

**Independent Test**: each kind of wrong file, and a new version that does not start.

**Acceptance Scenarios**:

1. **Given** a list that is not signed with the key in the program, or signed for another version, or without the file, **When** it is checked, **Then** the files go, the person is told, and that version is not tried again
2. **Given** a download that was cut off or changed, **When** it is checked, **Then** it goes, and the next look tries again
3. **Given** the new version fails within 10 seconds after "Restart to update", **When** it ends, **Then** the old one is back and starts, says so, and does not try that version again
4. **Given** the system refuses to replace the app, **When** Paguri starts again, **Then** the old one runs and says what to allow

### User Story 3 - The person decides (Priority: P2)

**Independent Test**: each choice in Options, and after a restart.

**Acceptance Scenarios**:

1. **Given** the option is off, **When** Paguri runs, **Then** it asks nobody and puts nothing in place when it quits
2. **Given** the option is off, **When** the person chooses "Check now" and there is a newer version, **Then** "Download" gets it, and only "Restart to update" puts it in place
3. **Given** a newer version, **When** the person skips it, **Then** nothing more is said or done about it until there is a newer one
4. **Given** an install that is only told, **When** there is a newer version, **Then** it is as in 011, and nothing is downloaded

### Edge Cases

- The computer shuts down, the person logs out, Paguri is killed, or on macOS is quit from the Dock: nothing is put in place.
- What a cut-off update left beside the app is removed by a later start.
- The option is turned off during a download: the download ends.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Whether an install updates itself MUST follow only from where the program is and whether its folder can be written to.
- **FR-002**: The option MUST be on by default, and off it MUST stop every request that the person did not ask for and the update at Quit. Whoever turned off the check of 011 has it off.
- **FR-003**: Before anything of a download runs, these MUST hold, in this order: the signature of the list by the key in the program, its signed comment names the version, the list names the file, the hash of the file. The hash is checked again right before the update.
- **FR-004**: Replacing MUST be undone when a step fails. The old copy stays until the new one has run for 10 seconds (after a restart) or has said its version (always, before it is put in place).
- **FR-005**: Every session MUST be stopped as with Quit before the app is replaced.
- **FR-006**: The requests MUST say nothing but `Paguri`, and only go to GitHub.
- **FR-007**: The skipped and the failed version MUST be kept.
- **FR-008**: `SECURITY.md` MUST say what is downloaded, from where, how it is checked and how to turn it off.

## Success Criteria *(mandatory)*

- **SC-001**: With the option on, a person runs a new version after one press or the next Quit, without a web page.
- **SC-002**: A test for each way in which a file can be wrong shows that it is not used.

## Assumptions

- Releases are as in 011, `contracts/packages.md`; nothing changes in how they are made.
- Versions before this one have no updater: they are updated by hand once more.

## Out of Scope

- Windows, a new signing key, going back to an older version, a system notification.
