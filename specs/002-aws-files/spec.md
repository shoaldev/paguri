# Feature Specification: Sessions and safe AWS files

**Feature Branch**: `feat/002-aws-files` (CONTRIBUTING.md, Branches)

**Created**: 2026-12-23

**Status**: Draft

**Input**: User description: The base of the app: what a session is, when it starts, renews and stops, and writing its keys to the AWS files without ever harming what the user has there. No window yet.

**Design reference**: `../paguri-design` at `5d8fe10`. `screens/Profiles.html`, cards 4 and 5

## Clarifications

### Session 2026-12-23

- Q: When two sessions have the same profile, does the app ask? → A: no. Starting one stops the other, as in Leapp. The old one is stopped only after the new one has its keys, so a failure does not lose both.
- Q: What is a “foreign” entry? → A: in the credentials file, an entry with the name of a profile that Paguri did not write, or that it wrote and someone has changed since. In the config file, only an entry with a role or a Single Sign-On setting: tools then pass over the credentials file (research R1).
- Q: What happens to such an entry in the config file when the person agrees? → A: after the copy, only the role and Single Sign-On lines go; region, output and the rest stay. Decided by the user.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Keys go in and come out cleanly (Priority: P1)

A person starts a session and other tools find its keys under the profile name; when it stops, the files are as they were.

**Why this priority**: it is the purpose of the app, and the place where a mistake costs the user most.

**Independent Test**: with files of many shapes, add an entry, remove it and compare with the original.

**Acceptance Scenarios**:

1. **Given** AWS files with comments, blank lines and other profiles, **When** a session starts and stops, **Then** both files are the same as before, byte for byte
2. **Given** no AWS files at all, **When** a session starts, **Then** the file is made, readable only by the user
3. **Given** an active session, **When** its keys are renewed, **Then** only its own entry changes

---

### User Story 2 - Nothing of mine is replaced without asking (Priority: P1)

A person who already has a profile with the same name is asked first and keeps a copy.

**Why this priority**: the entry may hold long-term keys that AWS does not show again.

**Independent Test**: put an entry with the same name in the file and start the session, once for each answer.

**Acceptance Scenarios**:

1. **Given** a foreign entry with the name of the profile, **When** the session starts, **Then** the app asks before writing anything
2. **Given** the question, **When** the person agrees, **Then** a copy of the file is kept beside it, then the entry is replaced
3. **Given** the question, **When** the person refuses, **Then** the session stays off and the files are not touched
4. **Given** an entry in the config file with the name of the profile and a role or Single Sign-On setting, **When** the session starts, **Then** the app asks too, because tools read that one first
5. **Given** an entry in the config file with only other settings, such as a region, **When** the session starts, **Then** the app does not ask and the config file is not touched

---

### User Story 3 - One session per profile (Priority: P2)

A person switches a profile from one role to another by starting the other session.

**Why this priority**: it is how Leapp users change roles without changing their scripts.

**Independent Test**: start two sessions with one profile and look at the states and the file.

**Acceptance Scenarios**:

1. **Given** an active session, **When** another with the same profile starts, **Then** the first stops once the second has its keys
2. **Given** an active session, **When** the start of another with the same profile fails, **Then** the first is still active

---

### User Story 4 - A crash leaves nothing behind (Priority: P2)

After the app is killed, its next start cleans up.

**Why this priority**: old keys left in a file are both a risk and a puzzle.

**Independent Test**: kill the app with an active session and start it again.

**Acceptance Scenarios**:

1. **Given** entries left by a killed app, **When** the app starts, **Then** they are removed and every session is off
2. **Given** a file being written, **When** the app is killed, **Then** the file is either the old or the new one, never half of it

### Edge Cases

- The file is a symbolic link: the target is changed and the link stays.
- Windows line endings, no newline at the end, an empty file, the same section twice.
- Another program changes the file between reading and writing.
- The environment names other files (`AWS_SHARED_CREDENTIALS_FILE`, `AWS_CONFIG_FILE`).
- The file cannot be read, parsed or written.
- The computer sleeps past the end of the keys.
- The workspace file was written by a newer version.
- A copy from an earlier replacement already exists.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: A session MUST be in one of three states: inactive, pending, active. All are inactive when the app starts.
- **FR-002**: A session MUST have an alias, a named profile and a region. A profile MAY be used by several sessions; at most one of them is active.
- **FR-003**: Starting a session MUST stop the active one with the same profile, after the new keys were obtained. Of two starts at the same time, the later wins.
- **FR-004**: Changing the profile or region of an active session MUST restart it.
- **FR-005**: `default` MUST always exist and cannot be renamed or deleted. Deleting another profile moves its sessions to `default`.
- **FR-006**: A profile name MUST be unique and use only letters, digits and `. _ - / @ + :`.
- **FR-007**: With `credential-file-method`, starting MUST write key, secret, token and region under the profile name in the credentials file; stopping MUST remove that entry.
- **FR-008**: Everything in the AWS files that Paguri did not write MUST stay the same byte for byte.
- **FR-009**: Before replacing a foreign entry, in either AWS file, the app MUST ask, and on agreement keep a copy of the file ending in `.before-paguri`. An earlier copy is never overwritten. In the config file only the role and Single Sign-On lines are taken out.
- **FR-010**: A file MUST be replaced atomically, under a lock, readable only by the user. A file that cannot be parsed MUST NOT be written.
- **FR-011**: Keys MUST be renewed 10 minutes before they end, measured by the clock of the system, and checked within 10 seconds after the computer wakes up. Failures that may pass are retried with growing pauses until the keys end; a refusal stops the session. Without a network the session stays active when its keys end, and gets new ones when the network is back (008).
- **FR-012**: Sessions, profiles and options MUST be kept between starts in a file without secrets that has a version number. A newer file is reported and left alone.
- **FR-013**: Logs and errors MUST NOT contain a key or a token.
- **FR-014**: The three quality gates MUST run on macOS, Windows and Linux for every change.

### Key Entities

- **Session**: alias, kind, named profile, region, pinned, state
- **Named profile**: a name, used by any number of sessions
- **Temporary keys**: key, secret, token, end; only in memory and in the credentials file
- **Owned entry**: which profile, in which file, and what was written, so a change by someone else is noticed

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For 10,000 generated files, adding and removing an entry gives back the original every time.
- **SC-002**: Two programs that change the file at the same time lose no change in 1,000 tries.
- **SC-003**: Killing the app at any moment of a write never leaves a broken file.
- **SC-004**: A test shows that a key put through every error and log path never comes out.

## Assumptions

- Other programs follow the same lock only if they are Paguri; for the rest, reading again just before writing makes the gap as small as it can be.
- Keys come from a stand-in source until 003.

## Out of Scope

- Getting keys from AWS (003, 007).
- `credential-process-method` (009).
- Any window (004).
