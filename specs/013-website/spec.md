# Feature Specification: Web site

**Feature Branch**: `docs/013-website` (CONTRIBUTING.md, Branches)

**Created**: 2026-12-26

**Status**: Implemented, but for what `tasks.md` leaves open

**Input**: User description: A home page and docs like those of Coris.

**Design reference**: `../shoal-design` at `a4808b5`. `paguri/screens/SiteHome.html`, `paguri/screens/SiteDocs.html`, `paguri/screens/SiteDocsFederated.html`

## Clarifications

### Session 2026-12-26

- Q: The design draws the logo of AWS in the sample window. → A: the site writes "AWS", as the app does since [011, research R8](../011-release/research.md).
- Q: Which pictures of the app? → A: of the program itself with its made-up sessions, not of the design: they show what people get.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Decide whether to try it (Priority: P1)

A person who has never heard of Paguri learns what it does, what it does not do and how to get it.

**Independent Test**: show the home page to someone who knows Leapp and ask what Paguri is.

**Acceptance Scenarios**:

1. **Given** the home page, **When** the person starts the second session of the sample window, **Then** the first stops and the terminal below shows the other role
2. **Given** the home page, **When** the person looks for the state of the project, **Then** it says that this is an alpha that nobody outside has reviewed

---

### User Story 2 - Get to a working session (Priority: P1)

A person follows the docs from the installation to a working AWS command, for each of the four ways to log in.

**Independent Test**: follow the page of one way to log in, with nothing else.

**Acceptance Scenarios**:

1. **Given** a page of the docs, **When** it names a button, a field or a message, **Then** the app has it with the same words
2. **Given** a word, **When** the person searches the docs for it, **Then** the pages with it are listed

### Edge Cases

- A phone, a light theme, no JavaScript.
- An address that does not exist.

## Requirements *(mandatory)*

- **FR-001**: The site MUST be plain files under `/paguri/` on GitHub Pages, deployed together with `install.sh`, whose address does not change.
- **FR-002**: The docs MUST describe only what a release does, and say what it does not do.
- **FR-003**: The site MUST load nothing from other hosts and count nobody.
- **FR-004**: Examples MUST use invented accounts (`111122223333`, Example Corp).
- **FR-005**: CI MUST build the site on every pull request.

## Success Criteria *(mandatory)*

- **SC-001**: No internal link or anchor is broken.
- **SC-002**: No page scrolls sideways from 320 px on.

## Out of Scope

- Other languages, versions of the docs, a blog.
