# Feature Specification: AWS Single Sign-On in the app

**Feature Branch**: `feat/005-integrations` (CONTRIBUTING.md, Branches)

**Created**: 2026-12-23

**Status**: Draft

**Input**: User description: Add an AWS Single Sign-On integration, log in, and have every role as a session. The first version for daily use.

**Design reference**: `../paguri-design` at `5d8fe10`. `screens/AddIntegration.html`, `screens/SessionActions.html` card 4, `screens/States.html` cards 2 and 3

## Clarifications

### Session 2026-12-23

- Q: Does the person choose which roles to add? → A: no. Every role becomes a session, as in Leapp.
- Q: What does Logout do with changes made to the sessions? → A: the sessions go, but the app remembers profile, region and pin for the next sync.

### Session 2026-12-24

- Q: What can Edit in the menu of an integration change? → A: the alias only. Another URL or region is another list of accounts: delete the integration and add a new one.
- Q: Does Sync in the top bar also log in to integrations that are logged out? → A: yes, one after the other. Cancel ends the login that is shown and those behind it.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - From nothing to a working tool (Priority: P1)

A person adds the integration of their company, logs in, starts a session and uses it.

**Why this priority**: this is the whole promise of the app.

**Independent Test**: on a clean computer, do it without touching a file.

**Acceptance Scenarios**:

1. **Given** an empty app, **When** the person fills in Add New Integration and logs in, **Then** one session per account and role appears, with the profile `default` and the default region
2. **Given** one of them, **When** the person starts it, **Then** an AWS command without a profile works

---

### User Story 2 - Keep up with changes (Priority: P1)

A person syncs and sees new roles; what they set stays.

**Why this priority**: roles change often, and losing settings would make people avoid Sync.

**Independent Test**: change the roles in the test account and sync.

**Acceptance Scenarios**:

1. **Given** a new role in AWS, **When** the person syncs, **Then** it appears as a session
2. **Given** a role that was removed, **When** the person syncs, **Then** its session stops and goes away
3. **Given** sessions with their own profile, region and pin, **When** the person syncs, **Then** they keep them
4. **Given** a failure in the middle, **When** the person syncs, **Then** the old list stays

---

### User Story 3 - The login ends (Priority: P1)

A person is told before the login ends and gets back to work quickly after it.

**Why this priority**: it happens every day.

**Independent Test**: shorten the login in the test account.

**Acceptance Scenarios**:

1. **Given** an active session, **When** the login ends in 15 minutes, **Then** a notification says so and offers to log in
2. **Given** active sessions, **When** the login ends, **Then** they stop, and one message names the integration
3. **Given** an ended login, **When** the person starts a session, **Then** the browser opens, and after the login the session starts

---

### User Story 4 - Rename and leave (Priority: P3)

A person renames, logs out of or deletes an integration.

**Why this priority**: rarely needed.

**Independent Test**: rename; log out and sync; then delete.

**Acceptance Scenarios**:

1. **Given** a logged-in integration, **When** the person logs out, **Then** its sessions go and the integration stays
2. **Given** an integration, **When** the person deletes it and confirms, **Then** it goes with its sessions and its login
3. **Given** an integration, **When** the person edits it, **Then** they can give it another alias, and its sessions and its login stay

### Edge Cases

- Two integrations with the same start URL.
- An alias of an account that changes in AWS.
- Deleting an integration whose session is used as an assumer (007).
- Sync pressed twice.
- Closing the login window.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Add New Integration MUST ask for alias, portal URL and region, and check them before the browser opens.
- **FR-002**: After a login, every account and role MUST become a session named after the account.
- **FR-003**: A sync MUST recognize a session by integration, account number and role name, and keep its profile, region and pin.
- **FR-004**: Sync MUST be offered for all integrations in the top bar and for one in its menu.
- **FR-005**: Logout and Delete MUST do what the design says; Delete asks first.
- **FR-006**: When a login ends, its active sessions MUST stop. Fifteen minutes before, a notification appears if one is active.
- **FR-007**: Starting a session whose login ended MUST log in first and then start it.
- **FR-008**: The state of each integration MUST be visible in the sidebar.
- **FR-009**: Edit MUST change the alias of an integration. Its portal URL and region are shown and cannot be changed.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A new person gets from the empty app to a working AWS command in under three minutes, without help.
- **SC-002**: The people who build Paguri use it for a week without going back to another tool.

## Assumptions

- Sessions from an integration cannot be edited, only given another profile or region. One that is deleted returns with the next sync.

## Out of Scope

- Other kinds of integration.
