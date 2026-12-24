# Feature Specification: credential_process

**Feature Branch**: `feat/009-credential-process` (CONTRIBUTING.md, Branches)

**Created**: 2026-12-23

**Status**: Draft

**Input**: User description: The second way to hand out credentials: tools ask Paguri when they need keys, and none are written to disk.

**Design reference**: `../shoal-design` at `d9727a1`. `paguri/screens/Options.html` cards 1 and 2, `paguri/screens/Profiles.html` card 5

## User Scenarios & Testing *(mandatory)*

### User Story 1 - No keys on disk (Priority: P1)

A person chooses `credential-process-method`, and tools keep working.

**Why this priority**: companies with strict rules ask for it.

**Independent Test**: choose it, start a session, run a tool and look at the files.

**Acceptance Scenarios**:

1. **Given** the method is chosen, **When** a session starts, **Then** the AWS config file has an entry that asks Paguri, and the credentials file has none
2. **Given** an active session, **When** a tool runs longer than one set of keys lasts, **Then** it goes on without an error
3. **Given** active sessions, **When** the person changes the method, **Then** they stop first, and the app says so

---

### User Story 2 - Clear answers in the terminal (Priority: P2)

A person whose tool gets no keys reads why.

**Why this priority**: the error appears far from the app.

**Independent Test**: ask with the app closed and with the session off.

**Acceptance Scenarios**:

1. **Given** the app is not running, **When** a tool asks, **Then** one sentence says so and what to do
2. **Given** the session is off, **When** a tool asks, **Then** one sentence says so

---

### User Story 3 - The command is there (Priority: P2)

The app makes sure that the `paguri` command can be found.

**Why this priority**: without it the method does not work.

**Independent Test**: choose the method on a clean computer.

**Acceptance Scenarios**:

1. **Given** the command cannot be found, **When** the method is chosen, **Then** the app offers to install it

### Edge Cases

- Another user of the same computer asks.
- The app is updated or moved while entries exist.
- Many tools ask at the same moment.
- The path of the app has spaces.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `paguri session generate <id>` MUST print the keys of an active session in the form that AWS tools expect, and nothing else.
- **FR-002**: It MUST answer only the user who runs the app, and only for active sessions.
- **FR-003**: It MUST NOT start the app, open the browser or ask anything. On failure it writes one sentence to the error output and ends with an error code.
- **FR-004**: The rules of 002 for the AWS files MUST hold for the config file too.
- **FR-005**: The entry MUST name the full path of the command.
- **FR-006**: Asking MUST not cause a call to AWS while the keys are valid for more than 10 minutes.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An answer takes under 100 milliseconds while the keys are valid.
- **SC-002**: A Terraform run longer than one set of keys ends without an error.
- **SC-003**: A second user of the computer cannot get keys.

## Assumptions

- The tool supports `credential_process`; some older tools and containers do not, which is why it is not the default.

## Out of Scope

- A server for containers.
