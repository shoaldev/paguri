# Feature Specification: Platform spikes

**Feature Branch**: `chore/001-platform-spikes` (CONTRIBUTING.md, Branches)

**Created**: 2026-12-23

**Status**: Draft

**Input**: User description: Before building anything, find out whether the interface, the tray and the keychain work together on macOS, Windows and Linux, and what to do where they do not.

**Design reference**: `../paguri-design` at `5d8fe10`. `screens/Main.html`, `screens/Tray.html`

## Clarifications

### Session 2026-12-23

- Q: What happens if the tray does not work together with the interface on a system? → A: the tray is tried in a process of its own. If that fails too, the first version ships without a tray on that system. The project does not go back to a web view for this alone.
- Q: Is the code kept? → A: no. It is thrown away; the written results are what later specs use.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Know that the interface is good enough (Priority: P1)

The team learns whether the chosen interface library can draw the sessions table, a form and a dialog, and take Vietnamese input.

**Why this priority**: everything after this is built on that choice.

**Independent Test**: run the spike on each system and fill in its row of the results.

**Acceptance Scenarios**:

1. **Given** a table of 200 rows, **When** the person scrolls it, **Then** it stays smooth and the row under the pointer is highlighted
2. **Given** a text field, **When** the person types Vietnamese with their usual input method, **Then** the text is right, also while it is being composed
3. **Given** a dialog over the table, **When** it opens and closes, **Then** focus goes into it and back to where it was

---

### User Story 2 - Know that the tray works beside the window (Priority: P1)

The team learns whether a tray icon and its menu can live in the same program as the window.

**Why this priority**: the tray is the riskiest part: the interface library does not provide one.

**Independent Test**: run the spike on each system, close the window and use the tray.

**Acceptance Scenarios**:

1. **Given** the app with its window open, **When** the person closes the window, **Then** the app keeps running and its tray menu can open the window again
2. **Given** the tray menu, **When** the list of sessions changes, **Then** the menu shows the new list the next time it opens
3. **Given** GNOME without the tray extension, **When** the app starts, **Then** the app can tell that no tray is shown

---

### User Story 3 - Know that secrets can be stored (Priority: P2)

The team learns whether the system keychain keeps values as long as AWS tokens.

**Why this priority**: every later feature stores secrets there, but a way around is easier to find than for the other two.

**Independent Test**: store, read back and delete a long value on each system.

**Acceptance Scenarios**:

1. **Given** a value of 8 KB, **When** it is stored and read back after a restart, **Then** it is the same
2. **Given** a locked keychain, **When** the app reads from it, **Then** the person is asked to unlock it, or the app gets a clear error

### Edge Cases

- Wayland and X11 both count as Linux; GNOME and KDE are both tried.
- A system the team has no machine for is marked “not tried”, not “works”.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The results MUST record, for each question and each of macOS, Windows, Linux GNOME and Linux KDE: works, works with a workaround, does not work, or not tried, with the versions used.
- **FR-002**: Each question that is not answered “works” MUST have a decision: the workaround, or what the first version leaves out.
- **FR-003**: The spikes MUST NOT use a real AWS account or real secrets.
- **FR-004**: A long call in the background MUST be shown to update the window without freezing it.
- **FR-005**: `docs/ARCHITECTURE.md` MUST be updated where a result changes a choice.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: All questions have an answer or a recorded reason for “not tried” on all four desktops.
- **SC-002**: Memory use and start time of the spike are written down for each system, as a baseline.

## Assumptions

- The person has access to the four desktops, on real or virtual machines.

## Out of Scope

- Any code that ships.
- Look and colors.
