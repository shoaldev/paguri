# Feature Specification: Named profiles and Options

**Feature Branch**: `feat/006-named-profiles` (CONTRIBUTING.md, Branches)

**Created**: 2026-12-23

**Status**: Draft

**Input**: User description: Give sessions a named profile, manage the profiles, and set the options. Tools such as sops and kustomize find the credentials by this name.

**Design reference**: `../shoal-design` at `d9727a1`. `paguri/screens/Profiles.html`, `paguri/screens/Options.html`, `paguri/screens/SessionActions.html` card 5

## Clarifications

### Session 2026-12-23

- Q: Which method is the default? → A: `credential-file-method`, chosen by the user on 2026-12-23: every tool that reads the AWS files works with it.
- Q: What do new sessions from an integration get? → A: `default`, as in Leapp.

### Session 2026-12-24

- Q: Is the length of a web console session set here? → A: no, with 010, which opens the console: until then it would have no effect. Decided by the user.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Use my team’s name (Priority: P1)

A person gives a session the profile name their team agreed on, and sops and kustomize work.

**Why this priority**: sops writes the profile name into encrypted files, so the name is not free to choose.

**Independent Test**: decrypt a file made with that name, and build with kustomize.

**Acceptance Scenarios**:

1. **Given** a session, **When** the person chooses Change, Named Profile and types a new name, **Then** the profile is made and the session uses it
2. **Given** an active session, **When** its profile changes, **Then** it starts again under the new name and the old entry goes
3. **Given** a file encrypted with `aws_profile`, **When** the session with that profile is active, **Then** sops opens it
4. **Given** a container with the AWS folder mounted, **When** the session is active, **Then** the same works inside it

---

### User Story 2 - Switch roles behind one name (Priority: P1)

A person goes from read-only to admin without changing scripts.

**Why this priority**: it is the daily use of shared profiles.

**Independent Test**: give two sessions one profile and switch.

**Acceptance Scenarios**:

1. **Given** two sessions with one profile, **When** the person starts the second, **Then** the first stops, a message says why, and the name now leads to the second

---

### User Story 3 - Tidy up (Priority: P2)

A person renames and deletes profiles in Options.

**Why this priority**: needed after some time.

**Independent Test**: rename a used profile, delete another.

**Acceptance Scenarios**:

1. **Given** a used profile, **When** the person renames it, **Then** all its sessions follow
2. **Given** a used profile, **When** the person deletes it, **Then** the app names the sessions first, and they go back to `default`

---

### User Story 4 - Replace what I had (Priority: P1)

A person who comes from another tool lets Paguri take over a name.

**Why this priority**: without it, the names that matter most cannot be used.

**Independent Test**: start a session whose profile is already in the file.

**Acceptance Scenarios**:

1. **Given** a foreign entry, **When** the session starts, **Then** the Replace question of the design appears and does what 002 says

### Edge Cases

- A name that differs only in case from another.
- A name with characters that AWS tools do not accept.
- Changing the method while sessions are active.
- A default region that the person’s account does not allow.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Change, Named Profile MUST offer the existing names and a new one.
- **FR-002**: Options MUST have the tabs General and Profiles of the design, beside IdP Url from 012.
- **FR-003**: Profiles MUST list each name with its number of sessions, and allow adding, renaming and deleting, except for `default`.
- **FR-004**: General MUST hold the default region, the way credentials are generated and the color theme. An option that a later spec adds, such as the length of a web console session (010), is not shown until then.
- **FR-005**: The Replace question MUST name the file and where the copy is kept.
- **FR-006**: Starting a session that stops another MUST show a message that names both and the profile.
- **FR-007**: Change, Region MUST work in the same way as the profile.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: sops with `aws_profile`, and kustomize and Terraform with `AWS_PROFILE`, work on the computer and in a container.
- **SC-002**: Two roles behind one name are switched in under five seconds, without touching a file.

## Assumptions

- The Replace question is built by 012; this spec adds nothing to it.
- One theme, One Dark Pro, is enough for the first version.

## Out of Scope

- `credential-process-method` (009).
- The length of a web console session (010).
