# Feature Specification: IAM Role Chained and IAM User

**Feature Branch**: `feat/007-chained-iam-sessions` (CONTRIBUTING.md, Branches)

**Created**: 2026-12-23

**Status**: Draft

**Input**: User description: Create sessions by hand: a role assumed from another session, and an IAM user with access keys and MFA.

**Design reference**: `../shoal-design` at `d9727a1`. `paguri/screens/AddSession.html`

## Clarifications

### Session 2026-12-23

- Q: Can a chained session start from another chained one? → A: no, for the first version. Review this if people need longer chains.
- Q: How long do the keys last? → A: 1 hour for a chained role, the most AWS allows when it is assumed from another role; 12 hours for an IAM user.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Assume a role (Priority: P1)

A person creates a session for a role in another account and starts it in one step.

**Why this priority**: many companies give access this way.

**Independent Test**: create one that starts from a Single Sign-On session and use it.

**Acceptance Scenarios**:

1. **Given** Add Session, **When** the person fills in IAM Role Chained, **Then** the session appears in the table
2. **Given** its assumer is off, **When** the person starts it, **Then** it starts, and the assumer stays off
3. **Given** its assumer needs a login, **When** the person starts it, **Then** the login comes first
4. **Given** a session, **When** the person chooses Create Chained Session, **Then** the form opens with the assumer filled in

---

### User Story 2 - Use access keys safely (Priority: P1)

A person with an IAM user stores its keys once and types an MFA code when needed.

**Why this priority**: some accounts have no other way in.

**Independent Test**: create one with an MFA device and start it twice.

**Acceptance Scenarios**:

1. **Given** Add Session, **When** the person fills in IAM User, **Then** the keys go to the keychain and are never shown again
2. **Given** a session with an MFA device, **When** the person starts it, **Then** the code is asked for
3. **Given** a code accepted earlier, still valid, **When** the person starts it again, **Then** no code is asked for
4. **Given** a wrong code, **When** the person confirms, **Then** the app says so and asks again

---

### User Story 3 - Check and correct (Priority: P2)

A person tests a session before relying on it, and edits it.

**Why this priority**: a role that does not trust the assumer is the usual mistake.

**Independent Test**: test a good and a refused role.

**Acceptance Scenarios**:

1. **Given** the form, **When** the person tests the credentials, **Then** the app says whether they work, and writes nothing
2. **Given** a session, **When** the person edits it, **Then** only the changed fields change, and an active session starts again

### Edge Cases

- Deleting an assumer: the sessions that use it are named, and go with it if the person agrees.
- An assumer that a sync removed.
- A role that asks for MFA, assumed from a Single Sign-On session: AWS refuses it, and the message says why.
- Closing the MFA question.
- A Role Session Name with characters that AWS does not accept.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Add Session MUST offer the access methods AWS IAM User and AWS IAM Role Chained, with the fields and order of the design.
- **FR-002**: A chained session MUST get keys through its assumer, whether or not that is active.
- **FR-003**: An IAM user session MUST get temporary keys from its access keys, with a code when it has an MFA device.
- **FR-004**: Access keys and the keys obtained with a code MUST be kept only in the keychain. A saved secret is never shown or copied.
- **FR-005**: An empty Role Session Name MUST be replaced by one that says Paguri and the user of the computer.
- **FR-006**: Test credentials MUST get keys and throw them away.
- **FR-007**: Role ARN, MFA device and access key ID MUST be checked for their form before saving.
- **FR-008**: Sessions made by hand MUST be editable and deletable.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A chained role works from a federated, a Single Sign-On and an IAM user session.
- **SC-002**: An IAM user with MFA types one code per 12 hours, also after a restart of the app.
- **SC-003**: No saved secret can be read in the app, its files or its logs.

## Assumptions

- The person knows the ARN of the role.

## Out of Scope

- IAM Role Federated (012).
- Chains of more than one role.
