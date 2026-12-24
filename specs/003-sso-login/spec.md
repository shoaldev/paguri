# Feature Specification: AWS Single Sign-On from the command line

**Feature Branch**: `feat/003-sso-login` (CONTRIBUTING.md, Branches)

**Created**: 2026-12-23

**Status**: Draft

**Input**: User description: Sign in to AWS IAM Identity Center in the browser, list the accounts and roles, get keys for one and write them, driven by a command for developers.

**Design reference**: `../shoal-design` at `d9727a1`. `paguri/screens/AddIntegration.html`, card 2

## Clarifications

### Session 2026-12-23

- Q: Which sign-in? → A: the one that shows a code to compare in the browser, as Leapp does.
- Q: Under which name? → A: “Paguri”. It is what the AWS page shows and it is never another program’s name.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Sign in and use a role (Priority: P1)

A person signs in once in the browser and the AWS CLI works with a role.

**Why this priority**: it proves the whole path from sign-in to a working tool.

**Independent Test**: with a personal test account, sign in, choose a role and run a harmless AWS command.

**Acceptance Scenarios**:

1. **Given** a start URL and its region, **When** the person runs the command, **Then** the browser opens and the same code is shown in both places
2. **Given** the page in the browser, **When** the person allows access, **Then** the accounts and roles are listed
3. **Given** a chosen role, **When** its keys are written, **Then** `aws sts get-caller-identity` with the profile names that role

---

### User Story 2 - Stay signed in (Priority: P2)

A person who signed in this morning does not sign in again until the sign-in ends.

**Why this priority**: signing in each hour would make the app useless, but it can follow the first path.

**Independent Test**: sign in, close everything, and get keys again later.

**Acceptance Scenarios**:

1. **Given** a sign-in that is still valid, **When** keys are requested after a restart, **Then** no browser opens
2. **Given** a sign-in that AWS allows to be extended, **When** it is about to end, **Then** it is extended without the person

---

### User Story 3 - Understand what went wrong (Priority: P2)

A person whose sign-in fails learns why and what to do.

**Why this priority**: sign-in depends on settings at the company that the person cannot see.

**Independent Test**: make each failure happen against a stand-in for AWS.

**Acceptance Scenarios**:

1. **Given** the page in the browser, **When** the person denies access, **Then** the app says that access was not allowed
2. **Given** no answer, **When** the time ends, **Then** the app says so and offers to try again
3. **Given** a wrong start URL or region, **When** the person signs in, **Then** the app says that there is no portal there

### Edge Cases

- Hundreds of accounts, delivered in pages, and AWS asking to slow down.
- No role assigned.
- The person cancels while the browser is open.
- The clock of the computer is wrong.
- No network, or a proxy.
- The keychain is locked, or there is none.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The app MUST sign in through the browser and show the code that the AWS page shows.
- **FR-002**: The app MUST register with AWS under the name Paguri.
- **FR-003**: It MUST wait for the answer at the pace AWS asks for, and stop when the person cancels.
- **FR-004**: It MUST list every account and role, also when AWS delivers them in pages or asks to slow down, with at most 5 requests at a time.
- **FR-005**: It MUST get temporary keys for a role and hand them to the session of 002.
- **FR-006**: The sign-in MUST be kept in the system keychain and nowhere else. Without a keychain, signing in fails with an explanation.
- **FR-007**: It MUST extend the sign-in when AWS allows it. Otherwise it reports that the sign-in ended.
- **FR-008**: Logging out MUST end the sign-in at AWS and remove it from the keychain.
- **FR-009**: Every failure MUST be one of a fixed list of kinds, each with one sentence for the person: not signed in, access denied, no network, slowed down, wrong input, keychain unavailable, AWS file not writable, unexpected.
- **FR-010**: The developer command MUST be left out of release builds.

### Key Entities

- **Integration**: alias, start URL, region, signed in or not
- **Sign-in**: token, its end, and what is needed to extend it; keychain only
- **Account role**: account number, account name, role name

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: From the command to a working AWS CLI in under two minutes, most of it in the browser.
- **SC-002**: 200 accounts are listed in under 30 seconds.
- **SC-003**: Every kind of failure has a test that does not use the network.
- **SC-004**: The question whether this kind of sign-in can be extended is answered with a real account and written down in research.md.

## Assumptions

- The person has the test account described in `docs/ARCHITECTURE.md`.
- The AWS China and GovCloud partitions are not supported.

## Out of Scope

- The window (005).
- The sign-in without a code; it may be added if a company blocks this one.
