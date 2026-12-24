# Feature Specification: IAM Role Federated

**Feature Branch**: `feat/012-iam-role-federated` (CONTRIBUTING.md, Branches)

**Created**: 2026-12-24

**Status**: Draft

**Input**: User description: Sessions for companies that log in with SAML: add one with the same fields as in Leapp, log in on the page of the company, and use the role. The first version for daily use. The owner’s company works this way, so it comes before AWS Single Sign-On.

**Design reference**: `../shoal-design` at `d9727a1`. `paguri/screens/Federated.html`; `paguri/screens/AddSession.html` cards 3 and 4; `paguri/screens/Profiles.html` card 4

## Clarifications

### Session 2026-12-24

- Q: In which order? → A: before AWS Single Sign-On (003, 005). Decided by the owner on 2026-12-24. Those two and 006 were built before this was known; 012 comes next.
- Q: Where does the person log in? → A: in a window of a browser that is installed (Chrome, Edge, Brave or Chromium), with a profile that only Paguri uses. The interface library has no web view. A browser of the person’s own, with its normal profile, cannot hand the login over.
- Q: How does the login reach Paguri? → A: the page of the company ends by sending the browser to the SAML address of AWS. Paguri takes what is sent there, and nothing else. **Changed after the tests with Google** (research R1): the window is an ordinary one that Paguri does not look into, small and without tabs like that of Leapp. When the person is logged in, they choose Continue in Paguri; it closes the window and gets the login from the same browser profile without a window. **Changed again on 2026-12-24** (research R13): the window closes by itself when the page has sent the login; Continue stays for when that is not noticed.
- Q: How long do the keys last? → A: one hour. They are renewed through the same browser profile, without a window as long as the company login is valid.
- Q: Can Paguri warn when a terminal has AWS keys in its own variables? → A: no, a program cannot see the variables of another one. The design explains how to check.
- Q: Which login pages? → A: any page that ends at the SAML address of AWS. Google Workspace is the one that has to work for the first version.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Follow the company’s Leapp guide (Priority: P1)

A person takes the guide that their company wrote for Leapp, types the same values into the same fields, and the profile works.

**Why this priority**: it is what the first users have in hand, and the whole promise of the app.

**Independent Test**: with a test login page and a personal AWS account, follow such a guide from an empty app.

**Acceptance Scenarios**:

1. **Given** Add Session with IAM Role Federated, **When** the person fills in Named profile, Session Alias, Region, Role ARN, SAML 2.0 Url and Identity Provider, **Then** the session appears in the table
2. **Given** that session, **When** the person starts it for the first time, **Then** a browser window opens on the page of the company
3. **Given** the window, **When** the person logs in, with a second factor if asked, **Then** the window closes by itself, or when they choose Continue in Paguri, and the session is active
4. **Given** an active session, **When** `AWS_PROFILE=<profile> aws sts get-caller-identity` runs, **Then** it names the account and the role of the session

---

### User Story 2 - Keep working (Priority: P1)

A person logs in once and works on until the company asks again.

**Why this priority**: keys last an hour; a window each hour would make the app useless.

**Independent Test**: let the keys end while the login is valid, then end the login at the company.

**Acceptance Scenarios**:

1. **Given** a valid company login, **When** the keys are about to end, **Then** they are renewed without a window
2. **Given** a valid company login, **When** the person starts the session, or another one with the same Url, **Then** it starts without a window
3. **Given** a company login that ended, **When** the keys are about to end, **Then** no window opens; a notification says so and offers to log in
4. **Given** that notification, **When** the person chooses Log in, **Then** the window opens, and after it the session goes on

---

### User Story 3 - Find the mistake (Priority: P1)

A person who typed something wrong learns what.

**Why this priority**: the values are long, and the usual mistakes are known from the guides companies write.

**Independent Test**: make each mistake against the test login page.

**Acceptance Scenarios**:

1. **Given** a role and an identity provider of different accounts, **When** the person fills in the form, **Then** the form says that both must be in the same account
2. **Given** a login that does not include the role, **When** the person logs in, **Then** the roles it does include are offered, and the chosen one is saved in the session
3. **Given** a refusal by AWS, **When** the login ends, **Then** the message says that the provider or the role does not accept it
4. **Given** no suitable browser, **When** the person starts the session, **Then** the message names the browsers that work

---

### User Story 4 - Take over from Leapp (Priority: P2)

A person whose AWS files still hold the profile from Leapp starts the session.

**Why this priority**: everyone who comes from Leapp has such an entry.

**Independent Test**: put an entry with the same name into the file and start.

**Acceptance Scenarios**:

1. **Given** an entry with the name of the profile that Paguri did not write, **When** the session starts, **Then** the Replace question of the design appears, and 002 says what follows

---

### User Story 5 - Manage login addresses (Priority: P3)

A person logs out of a Url, or changes and deletes it.

**Why this priority**: rarely needed, but the login must not stay for ever.

**Independent Test**: use the IdP Url tab for each.

**Acceptance Scenarios**:

1. **Given** a Url with a valid login, **When** the person logs out, **Then** its sessions stop and the next start asks for the login
2. **Given** a Url that sessions use, **When** the person deletes it, **Then** the app refuses and names the sessions

### Edge Cases

- The person closes the window before logging in, or cancels in Paguri: the session stays off, without an error.
- The person chooses Continue without having logged in: a message says that the login did not finish.
- The page of the company shows an error, or never reaches AWS.
- Two sessions with the same Url are started at once: one window, both start.
- The company allows only managed browsers or devices, so a separate profile is refused. The message says what the page said; nothing is done to get around it.
- The page refuses a browser that a program has opened. The same holds.
- What the browser sends to AWS is too old when it is used, because the clock is wrong.
- The role allows less than an hour.
- The browser is updated or closed while a renewal runs.
- The computer sleeps past the end of the keys.
- Company names, account numbers and addresses in logs.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Add Session MUST offer AWS IAM Role Federated with the fields, names and order of the design, and Edit Session MUST change them. The form is built here; 007 adds its access methods to it.
- **FR-002**: Role ARN and Identity Provider MUST be checked for their form and for being in the same account, the Url for being an `https` address, before saving.
- **FR-003**: SAML 2.0 Url MUST offer the addresses used before and accept a new one.
- **FR-004**: Starting MUST open the login in a window of an installed Chrome, Edge, Brave or Chromium, the default browser first if it is one of them, with a profile that only Paguri uses.
- **FR-005**: Paguri MUST read only what the browser sends to the SAML address of AWS. It MUST NOT read what the person types, the pages, the cookies or the passwords.
- **FR-006**: No other program on the computer MUST be able to control that browser through Paguri’s connection to it.
- **FR-007**: The browser MUST NOT be disguised: it is not made to look like something other than what it is, and a refusal by the page is shown, not worked around.
- **FR-008**: The keys MUST be asked for with the role and provider of the session, for one hour, and handed to the session of 002.
- **FR-009**: If the login does not include the role, the app MUST offer the roles it includes and save the choice.
- **FR-010**: Before the keys end, they MUST be renewed through the same browser profile without a window. If the page wants the person, the app MUST NOT open a window by itself; it notifies.
- **FR-011**: Sessions with the same Url MUST share one login and never open two windows.
- **FR-012**: The login MUST go on by itself when the page has sent a login to AWS, noticed only by the host and the number of bytes, and when the person chooses Continue. A window that closed without a login coming of it MUST be said, and the next one MUST wait for Continue. Cancel MUST end the start, and so MUST closing the window without a login where the system tells of it; in each case the browser that Paguri opened MUST be gone.
- **FR-013**: The IdP Url tab MUST list each address with its state and number of sessions, and allow adding, editing, deleting and logging out. Logging out removes the login from the browser profile.
- **FR-014**: What Paguri takes of what the browser sends to AWS MUST stay in memory, be used once, and never be logged. Account numbers, addresses and names MUST NOT be logged either.
- **FR-015**: A foreign entry MUST bring up the Replace question, which 006 has built.
- **FR-016**: Every failure MUST have one sentence that says what to do.
- **FR-017**: Tests MUST use a stand-in login page and a stand-in for AWS, with invented accounts.

### Key Entities

- **Federated session**: a session with role, identity provider and login address
- **Login address**: an address used by any number of sessions; logged in or not
- **Company login**: what the browser keeps after a login; only in the browser profile of Paguri
- **Login response**: what the page sends to AWS: the roles it allows and who the person is; in memory, for minutes

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A person with a guide written for Leapp has a working profile in under three minutes, without help.
- **SC-002**: During a working day with a valid company login, no window opens after the first.
- **SC-003**: With the Google Workspace of a test account, 20 starts out of 20 succeed on macOS.
- **SC-004**: Each mistake listed in the third story gives its own message.
- **SC-005**: A search through logs, workspace file and AWS files after a day of use finds no login response and no cookie.

## Assumptions

- A test needs a personal AWS account with an identity provider and a role, and a login page: Keycloak on the computer for most tests, a Google Workspace of one’s own for the last. AWS Organizations is not needed.
- Paguri is not used with the account of a company until the people who run it have agreed.
- The person has one of the browsers. macOS comes with none of them.

## Out of Scope

- Typing the company password into Paguri, as command line tools do.
- Firefox and Safari.
- Reading all roles of a login as sessions at once; Leapp does not do it either.
- The AWS China and GovCloud partitions.
