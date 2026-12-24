# Implementation Plan: IAM Role Federated

**Branch**: `feat/012-iam-role-federated` | **Date**: 2026-12-24 | **Spec**: [spec.md](./spec.md)

## Summary

A session with role, identity provider and login address. Starting it opens the page of the company in an ordinary window of an installed browser, with a
profile of Paguri's own. When the page has sent the login, or the person chooses Continue, Paguri closes the window, starts the same profile without a window, takes the
response that the page sends to AWS, and exchanges it for keys of one hour. Later starts and renewals need only the second half. The window of Paguri gets the form for
sessions, the waiting dialog, the choice of another role and the IdP Url tab.

This way was chosen after tests with Google, which refuses a window that Paguri is connected to (research R1).

## Technical Context

**Language/Version**: Rust 1.100.1, edition 2024

**Primary Dependencies**: `aws-sdk-sts`, `roxmltree`, `base64`, `form_urlencoded` in `paguri_aws`; `interprocess` in `paguri_service`, on Windows only

**Storage**: login addresses in `workspace.json`; the login in a browser profile for each address, written by the browser

**Testing**: `cargo test`; a stand-in for AWS as in 003, a stand-in for the browser, window tests without a display. The real browser with a page of our own is a test that runs only when asked for

**Target Platform**: macOS, Windows, Linux, with Chrome, Edge, Brave or Chromium

**Project Type**: desktop app

**Performance Goals**: a start with a valid login in a few seconds; the wait is for the page and AWS

**Constraints**: no window without the person's action; the pages, cookies and typing are never read; the browser is not disguised

**Scale/Scope**: a few addresses, tens of sessions; responses up to 100,000 characters

## Constitution Check

*Checked before research and again after design: no violation.*

| Principle | Holds? | How |
|---|---|---|
| I. Core crates without GPUI | yes | Browser, login and renewal are in `paguri_service`; the window sends commands. |
| II. Core logic is tested | yes | ARNs, addresses and responses with unit tests; login, renewal and roles with service tests; dialogs with window tests. Invented accounts only. |
| III. Secrets | yes | The login stays in the browser profile and is never read. The response is in a `secrecy` type, is moved into the one call that uses it, and has no `Debug` text. |
| IV. AWS files | yes | Keys go through 002; the Replace question is that of 006. |
| V. Honest about itself | yes | No switch hides how the browser was started; renewals say HeadlessChrome. The page of the company is contacted by the browser, at the person's request; Paguri itself talks only to AWS. |
| VI. Works like Leapp | yes | Same fields and names. The window is a browser's, as the design's README explains, and has a Continue that Leapp does not need, for when the login is not noticed (research R13). |
| VII. Libraries behind our types | yes | STS and XML stay in `paguri_aws`; the browser in one module. |
| VIII. Simplicity | yes | No new crate or trait. The DevTools client is six messages, not a library. |

## Project Structure

### Documentation (this feature)

```text
specs/012-iam-role-federated/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md
├── contracts/service.md, contracts/window.md
├── spike/login.py, spike/results.md   # what was tried, and the test with a real page
└── tasks.md                           # by /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── paguri_core/src/
│   ├── address.rs                  # new: login address
│   ├── session.rs, list.rs         # the kind, ARNs, role and type in the table
│   └── workspace.rs                # changes of the data model
├── paguri_aws/
│   ├── src/saml.rs                 # new: login response, keys with SAML
│   └── tests/saml.rs
├── paguri_service/
│   ├── src/browser.rs              # new: find, start, take the response
│   ├── src/tunnel.rs               # new: notice the login of the window
│   ├── src/saml.rs                 # new: a response and keys of an address
│   ├── src/addresses.rs            # new: windows, Continue, log out
│   ├── src/lib.rs, integrations.rs, sessions.rs   # commands, the shared queue of logins
│   └── tests/federated.rs, browser.rs
├── paguri_ui/
│   ├── src/session_form.rs         # new: Add and Edit
│   ├── src/login_window.rs         # new: the waiting dialog
│   ├── src/choose_role.rs          # new
│   ├── src/options.rs              # IdP Url
│   ├── src/title_bar.rs, table.rs, action_bar.rs, window.rs, messages.rs, tests.rs
│   └── examples/samples.rs
└── paguri/src/main.rs              # one source of keys for both kinds
```

**Structure Decision**: the crates of `docs/ARCHITECTURE.md`. That document gets the new dependencies, the order that was really built, and the browser profiles.

## Order and risks

1. `paguri_core`, then `paguri_aws`.
2. The browser, tried with a page of our own; on Windows as early as possible. Then login and keys in the service.
3. The form and the waiting dialog (story 1), renewal and notification (story 2), the mistakes (story 3).
4. Story 4 needs only a test: 006 built the question. Then IdP Url (story 5).
5. By hand ([quickstart.md](./quickstart.md)).

| Risk | What then |
|---|---|
| Google keeps the login without a window, but a real SAML app behaves differently | `login.py plain` with a SAML app of one's own, best before story 1 is built. If it fails, C with its price (research R1) |
| A company refuses a browser without a window | sessions of that company cannot start; the message says that the login did not finish. No disguise |
| The login is not noticed (research R13) and the person forgets Continue | the dialog says when; Windows and Linux go on when the window is closed |
| Windows: handles for the pipe, ending the browser politely | not tried so far |
| A browser update changes a switch | the test with the real browser finds it |

## Complexity Tracking

Nothing to justify.
