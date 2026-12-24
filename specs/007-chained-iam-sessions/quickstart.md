# Quickstart: IAM Role Chained and IAM User

Tests, without a network: `cargo test --workspace`. The window with invented sessions: `cargo run -p paguri_ui --example samples`.

## Test account

The personal account of 003 or 012, **never a company's**. In IAM:

1. A user `paguri-test` with an access key and a virtual MFA device, and no permission except to assume the roles below.
2. Three roles: one that trusts the user and the role of Single Sign-On, one that trusts nobody, one that trusts both but asks for `aws:MultiFactorAuthPresent`.

Delete the access key afterwards.

## First: what AWS answers

Before the errors are mapped (research R3), with the AWS CLI. Write only the names of the errors into R3.

| | Name of the error |
|---|---|
| `aws sts get-session-token` with a wrong code | |
| the same with a code used before | |
| with a wrong device | |
| with a wrong secret, and with a wrong key ID | |
| `aws sts assume-role` of the role with MFA, with keys obtained with a code (R6) | |

## By hand

What should happen is in [contracts/window.md](./contracts/window.md). Copy `~/.aws` first.

| | Expected | Result |
|---|---|---|
| Form, code dialog and messages beside `../shoal-design/paguri/exports/AddSession.png` | same layout, labels, colors | |
| Chained from Single Sign-On, SAML and the user (SC-001) | `aws sts get-caller-identity` names the role each time; the assumer stays off | |
| The same with the login ended | the login, then the session | |
| CloudTrail, or the ARN of `get-caller-identity`, without a Role Session Name | `paguri-<user>` | |
| The user with MFA: start, stop, start, quit, start (SC-002) | one code | |
| Leave it on for 12 hours | a message with Enter code; no dialog by itself | |
| A wrong code, then a right one | asked again, then active | |
| The role with MFA, from the user and from Single Sign-On | works; refused, and the message says why | |
| The role that trusts nobody: Test credentials | access denied; `~/.aws` and `workspace.json` unchanged | |
| Log out of the integration, sync, start the chained session | works without an edit | |
| Delete the user | the chained session is named and goes too; the keychain has no entry | |
| Lock the keychain, create a user | the form says so; no session is left | |
| Search `workspace.json`, `~/.aws` and the output of the app for the secret, the key ID and a code (SC-003) | nothing | |
| Windows: the entry with MFA keys, longer than 2,560 bytes | read again after a restart | |
