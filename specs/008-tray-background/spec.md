# Feature Specification: Tray and running in the background

**Feature Branch**: `feat/008-tray-background` (CONTRIBUTING.md, Branches)

**Created**: 2026-12-23

**Status**: Draft

**Input**: User description: A tray icon with a menu to start and stop sessions, notifications, and reliable work through sleep, lost network and quit.

**Design reference**: `../shoal-design` at `d9727a1`. `paguri/screens/Tray.html`, `paguri/screens/States.html` cards 2 and 3

## Clarifications

### Session 2026-12-23

- Q: Does quitting ask when sessions are active? → A: no. They stop and the app quits.
- Q: And where there is no tray? → A: closing the window minimizes it, so that the app does not disappear while it runs.

### Session 2026-12-24

- Q: Does a session stop when its keys end without a network? → A: no. It stays active, and gets new keys as soon as the network is back. This changes FR-011 of 002.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Switch without the window (Priority: P1)

A person starts and stops sessions from the tray.

**Why this priority**: most of the day the window is closed.

**Independent Test**: close the window and switch from the menu.

**Acceptance Scenarios**:

1. **Given** the tray menu, **When** the person clicks a session, **Then** it starts, or stops if it is active
2. **Given** active and pinned sessions, **When** the menu opens, **Then** active ones come first with a check mark, then the pinned ones
3. **Given** a session whose login ended, **When** the person clicks it, **Then** the browser opens to log in

---

### User Story 2 - See the state at a glance (Priority: P2)

The icon tells whether something runs or needs a login.

**Why this priority**: it saves opening the menu.

**Independent Test**: go through the three states on each system.

**Acceptance Scenarios**:

1. **Given** no active session, one active, a login that ended, **When** the person looks at the icon, **Then** the three look different, also without color

---

### User Story 3 - It just keeps working (Priority: P1)

A person closes the laptop, travels, opens it and works on.

**Why this priority**: keys that ended without a word are the most common complaint about tools like this.

**Independent Test**: sleep past the end of the keys; take the network away and give it back.

**Acceptance Scenarios**:

1. **Given** keys that ended during sleep, **When** the computer wakes up with a network, **Then** they are new within a minute
2. **Given** no network, **When** the keys are about to end, **Then** the app keeps trying and says so once
3. **Given** the network returns, **When** the app tries again, **Then** the message goes away

---

### User Story 4 - Leave nothing behind (Priority: P1)

A person quits, and the keys are gone.

**Why this priority**: constitution III.

**Independent Test**: quit, log out of the computer and shut it down, each with active sessions.

**Acceptance Scenarios**:

1. **Given** active sessions, **When** the person quits, **Then** the entries are removed first
2. **Given** the system shuts down, **When** the app is told, **Then** the entries are removed; if there was no time, the next start does it

### Edge Cases

- GNOME without the extension that shows tray icons: the app says so once.
- A second start of the app shows the window of the first.
- Notifications that the system has turned off.
- A change of time zone or of the clock.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The tray menu MUST hold the entries and rules of the design, using only what a system menu can show.
- **FR-002**: The icon MUST have the three states of the design, in one color on macOS.
- **FR-003**: Closing the window MUST keep the app running where a tray is shown, and minimize it where not.
- **FR-004**: After waking up, keys that ended or are about to end MUST be renewed at once.
- **FR-005**: A message about the network MUST appear once per outage, not per try.
- **FR-006**: Quitting MUST remove the entries of all active sessions before the app ends.
- **FR-007**: Only one copy of the app MUST run per user.
- **FR-008**: Notifications MUST be grouped by integration.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After a sleep longer than the life of the keys, tools work again within a minute, 20 times out of 20.
- **SC-002**: 24 hours with 5 active sessions show no growth in memory and no missed renewal.
- **SC-003**: After quitting, no entry of Paguri is left in the AWS files.

## Assumptions

- The results of 001 decide how the tray is built, and on which systems.

## Out of Scope

- Starting with the computer: not in Leapp’s documentation; a later spec if people ask.
