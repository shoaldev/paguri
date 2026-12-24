# Feature Specification: Main window

**Feature Branch**: `feat/004-main-window` (CONTRIBUTING.md, Branches)

**Created**: 2026-12-23

**Status**: Draft

**Input**: User description: The window of the app: sidebar, top bar, sessions table and the bar at the bottom, laid out like Leapp with the look of Paguri.

**Design reference**: `../shoal-design` at `d9727a1`. `paguri/screens/Main.html`, `paguri/screens/States.html` card 1, `paguri/screens/SessionActions.html` cards 1 and 3

## Clarifications

### Session 2026-12-23

- Q: Real sessions? → A: the table shows what 002 holds. A development build can fill it with samples; a release build cannot.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - See and start sessions (Priority: P1)

A person sees all sessions in one table and starts or stops one.

**Why this priority**: it is the screen people look at all day.

**Independent Test**: with sample sessions, start and stop by mouse and by keyboard.

**Acceptance Scenarios**:

1. **Given** the table, **When** the person double-clicks a row, **Then** the session starts, and stops at the next double-click
2. **Given** a selected row, **When** the person presses Start Session in the bar, **Then** the session starts and the bar offers Stop Session
3. **Given** an active session, **When** the table is shown, **Then** it is at the top, with a stop icon and a green dot
4. **Given** a session that is starting, **When** the table is shown, **Then** the row shows that it is busy

---

### User Story 2 - Find a session (Priority: P1)

A person with hundreds of roles finds one by typing.

**Why this priority**: companies have many accounts.

**Independent Test**: with 500 sample sessions, search by alias, role, profile and region.

**Acceptance Scenarios**:

1. **Given** the search field, **When** the person types part of a name, **Then** only matching rows stay
2. **Given** no match, **When** the table is shown, **Then** it says so and offers to clear the search

---

### User Story 3 - First run (Priority: P2)

A person who opens the app for the first time sees what to do.

**Why this priority**: without it the window is empty.

**Independent Test**: start with no sessions.

**Acceptance Scenarios**:

1. **Given** no sessions, **When** the app opens, **Then** Add Integration and Add Session are offered

---

### User Story 4 - Only the keyboard (Priority: P2)

A person does everything without a mouse.

**Why this priority**: the people who use this app live in the terminal.

**Independent Test**: repeat the first two stories without a mouse.

**Acceptance Scenarios**:

1. **Given** the window, **When** the person uses Tab, arrows, Enter and the menu key, **Then** every action can be reached and the focus is always visible

### Edge Cases

- Long aliases and role names; two sessions with the same alias.
- The smallest window size, and a hidden sidebar.
- A list that changes while the person has a row selected.
- A change of display scale.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The window MUST have the parts, sizes, colors and labels of the design.
- **FR-002**: The table MUST have the columns Session, Role, Provider, Named Profile and Region, and sort by a column when its name is clicked. Active sessions stay on top.
- **FR-003**: The person MUST be able to start and stop a session by double-click, icon, menu, bar and keyboard.
- **FR-004**: The right-click menu MUST hold the actions of the design. An action that a later spec adds is not shown until then.
- **FR-005**: Search MUST match alias, role, profile and region, without regard to case.
- **FR-006**: The sidebar MUST show All Sessions, Pinned, Integrations and Saved segments, and can be hidden. Pinning is part of this spec.
- **FR-007**: A failure MUST appear as a message at the bottom right that says what to do; errors stay until closed.
- **FR-008**: Size and place of the window and the sidebar MUST be kept between starts.
- **FR-009**: The window MUST draw the state it is given and hold none of its own beyond selection, search and layout.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: 500 sessions scroll and filter without a visible delay.
- **SC-002**: Next to the exported image of the design, layout and labels are the same.
- **SC-003**: Every action of the first two stories is done with the keyboard alone.

## Assumptions

- The colors and fonts come from the design repository.

## Out of Scope

- Adding things (005, 007).
- Changing the profile (006).
- Filters, segments and columns (010).
