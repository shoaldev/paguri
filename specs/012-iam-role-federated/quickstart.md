# Quickstart: IAM Role Federated

Tests, without a network and a browser: `cargo test --workspace`. The window with invented sessions: `cargo run -p paguri_ui --example samples`.

## The login page

Which way works with Google was tried on 2026-12-24 ([spike/results.md](./spike/results.md)). Still to do, with a SAML app of one's own and **never a company's**:

```sh
cd specs/012-iam-role-federated/spike
python3 login.py plain https://…     # the SAML 2.0 Url; log in, press Enter: three times OK
```

The login in the window ends at AWS, as in any browser. The browser profile is new and deleted at the end.

## Test account

1. A personal AWS account, without AWS Organizations.
2. A login page: Keycloak on this computer with the client `urn:amazon:webservices`, and for SC-003 a Google Workspace of one's own with a SAML app for AWS.
3. In IAM: an identity provider from the metadata of that page, and two roles that trust it.

The SAML 2.0 Url must be `https`, for Keycloak too: give it a certificate that the computer trusts.

## By hand

What should happen is in [contracts/window.md](./contracts/window.md). Copy `~/.aws` first.

| | Expected | Result |
|---|---|---|
| Form, waiting dialog, Choose another role, IdP Url beside `../shoal-design/paguri/exports/Federated.png` | same layout, labels, colors | |
| From an empty app with a guide written for Leapp (SC-001) | under three minutes; `aws sts get-caller-identity` names account and role | |
| 20 starts with Google Workspace (SC-003) | 20 | |
| A working day (SC-002) | no window after the first | |
| End the login at the company, wait for the renewal | no window; a notification; Log in; the session goes on | |
| Each mistake of story 3 (SC-004) | its own sentence | |
| Close the window before logging in, then Cancel on macOS; Cancel; quit Paguri | inactive without an error; no browser of Paguri is left | |
| Log in and touch nothing else | the window closes by itself, without a warning bar; the session is active | 2026-12-24, macOS, Google: closed; the bar not noted |
| Continue without a login | the message; no browser is left | |
| End Paguri by force while the window is open, start again | the message about the open window | |
| Two sessions with one address at once | one window, both active | |
| An entry left by Leapp | the Replace question; the copy is there | |
| Log out in IdP Url | sessions stop, the folder in `saml/` is gone, the next start asks | |
| Behind an HTTP proxy | the login works | |
| Search logs, `workspace.json`, `~/.aws` after a day (SC-005) | no response, no cookie | |
| Windows and Linux: one login, one renewal | | |
