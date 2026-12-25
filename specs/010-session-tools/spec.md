# Feature Specification: Session tools

**Feature Branch**: `feat/010-session-tools` (CONTRIBUTING.md, Branches)

**Created**: 2026-12-23

**Status**: Draft

**Input**: User description: The rest of what Leapp users expect: the web console, Copy, filters, saved segments and columns.

**Design reference**: `../shoal-design` at `d9727a1`. `paguri/screens/SessionActions.html` cards 1, 2, 6 and 7, `paguri/screens/Options.html` (Web Console)

## Clarifications

### Session 2026-12-23

- Q: What did the design guess? → A: Leapp’s documentation does not describe its filters, column chooser and the entries of Copy. Compare them with a running Leapp before planning.

### Session 2026-12-24

- Q: Where is the length of a console session set? → A: in Options, General, added by this spec and not by 006. Decided by the user.

### Session 2026-12-25

- Q: The comparison with a running Leapp was not made. Wait for it? → A: no, the design is followed as it is. Whoever compares later corrects labels and entries. Decided by the user.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Open the web console (Priority: P1)

A person opens the AWS console as the role of a session.

**Why this priority**: it is used as often as the terminal.

**Independent Test**: open it for a Single Sign-On and a chained session.

**Acceptance Scenarios**:

1. **Given** a session, **When** the person chooses Open Web Console, or clicks with Ctrl or Command, **Then** the browser opens the console with the role and region of the session
2. **Given** an inactive session, **When** the person opens the console, **Then** it works without making the session active
3. **Given** an IAM user session, **When** its menu opens, **Then** the entry is not there

---

### User Story 2 - Copy (Priority: P2)

A person copies the account number, role ARN, profile name or console address.

**Why this priority**: small, but constant.

**Independent Test**: copy each and paste it.

**Acceptance Scenarios**:

1. **Given** a session, **When** the person chooses Copy and an entry, **Then** it is on the clipboard

---

### User Story 3 - Narrow the list (Priority: P2)

A person filters by provider, profile, region or integration and saves it as a segment.

**Why this priority**: search is enough for most.

**Independent Test**: save a segment and use it after a restart.

**Acceptance Scenarios**:

1. **Given** filters that are set, **When** the person saves a segment, **Then** it appears in the sidebar and applies with a click

---

### User Story 4 - Choose columns (Priority: P3)

A person hides columns.

**Why this priority**: comfort.

**Independent Test**: hide one and restart.

**Acceptance Scenarios**:

1. **Given** the column menu, **When** the person turns one off, **Then** it stays off

### Edge Cases

- Another account is open in the console of the browser: AWS asks to sign out first.
- A segment whose integration or profile is gone.
- A console address is as good as a password for 15 minutes.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The console MUST open with the role and region of the session, for the length set in Options where AWS allows it. For a chained session AWS does not, and the option is left out.
- **FR-002**: A console address MUST NOT be logged, and copying it warns that anyone who has it can get in.
- **FR-003**: Copy MUST offer the entries of the design; an entry that has no value for the session is not shown.
- **FR-004**: Filters MUST combine, also with search. Segments MUST be kept between starts and can be deleted.
- **FR-005**: Session MUST always be shown; the other columns can be hidden.
- **FR-006**: Options, General MUST hold the length of a web console session, from 1 to 12 hours, at first 1 hour.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: The console opens within three seconds of the click.
- **SC-002**: A Leapp user finds each of these without being told where it is.

## Assumptions

- One console at a time per browser, as without an extension.

## Out of Scope

- Multi-Console and its browser extension.
- SSM sessions.
