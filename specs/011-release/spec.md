# Feature Specification: First release

**Feature Branch**: `build/011-release` (CONTRIBUTING.md, Branches)

**Created**: 2026-12-23

**Status**: Draft

**Input**: User description: Review the security of the app, package it for macOS, Windows and Linux, and give companies what they need to approve it.

## Clarifications

### Session 2026-12-23

- Q: Update by itself? → A: no. The first version tells that a new one exists and where to get it.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Install it (Priority: P1)

A person installs Paguri without warnings from the system.

**Why this priority**: nobody trusts a credentials tool that the system warns about.

**Independent Test**: install on a clean computer of each system.

**Acceptance Scenarios**:

1. **Given** a clean macOS, Windows, Ubuntu and Fedora, **When** the person installs and opens the app, **Then** no warning about an unknown developer, and 005 works

---

### User Story 2 - Approve it (Priority: P1)

The people who run a company’s cloud read what the app does and decide.

**Why this priority**: without them nobody may use it at work.

**Independent Test**: give the page to someone outside the project and answer their questions from it.

**Acceptance Scenarios**:

1. **Given** the security page, **When** an SRE reads it, **Then** it says what is stored and where, which calls to AWS are made and under which name, and how to report a problem

---

### User Story 3 - Know about new versions (Priority: P2)

A person sees that there is a new version.

**Why this priority**: security fixes have to reach people.

**Independent Test**: publish a test version.

**Acceptance Scenarios**:

1. **Given** a newer version, **When** the app checks, **Then** it says so once, with a link
2. **Given** the check is turned off, **When** the app runs, **Then** it asks nobody

### Edge Cases

- A download that was changed on the way.
- An update while sessions are active.
- With `credential-process-method` the AWS config file names the program itself (009, research R3 and R5):
  - Windows: `cmd` cannot run a path with spaces and brackets, so the app must not be installed in `C:\Program Files (x86)`.
  - Linux: an AppImage runs from a folder that changes; the entry has to name the AppImage.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Someone outside the project MUST review: where secrets are kept, the local socket (on Windows a pipe: who may ask it for keys, and whether another program can pose as Paguri with a faked process number), the rights of the files, the dependencies. Every serious finding is fixed before the release.
- **FR-002**: Packages MUST be signed: signed and notarized on macOS, signed on Windows, checksums with a signature on Linux.
- **FR-003**: Each release MUST be made by CI from a tag, with notes made from the commits.
- **FR-004**: The check for new versions MUST send nothing but the request, and can be turned off.
- **FR-005**: Removing the app MUST leave no key or token behind, or say how to remove them.
- **FR-006**: Before the release, the use of the AWS logo and the name Paguri MUST be checked against the rules of their owners and for conflicts.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: The app installs and 005 works on a clean computer of each system, on the first try.
- **SC-002**: No open finding of high severity.
- **SC-003**: One person who runs a company’s cloud can decide from the security page alone.

## Assumptions

- The owner has an Apple Developer account and a certificate for Windows; both cost money.
- The license is Apache-2.0, as in Coris; confirm before the repository is made public.

## Out of Scope

- App stores and package repositories.
- Installing updates.
