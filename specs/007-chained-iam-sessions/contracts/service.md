# Contract: the service

Adds to [005](../../005-integrations/contracts/service.md) and [012](../../012-iam-role-federated/contracts/service.md).

## Commands

| Command | Does |
|---|---|
| Create session (draft, access keys). **Replaces** Add federated session | checks and saves; for an IAM User the keys go to the keychain, and are required |
| Edit session (session, draft, access keys). **Replaces** Edit federated session | the same; no keys means those that are kept. Restarts it if it is active and more than the alias changed |
| Test session (session, draft, access keys). **New** | gets keys for the draft and drops them; saves nothing, starts nothing |
| Cancel test. **New** | the form closed or something was typed: no answer comes |
| Confirm code (session, code). **New** | the code of an IAM User; six digits |
| Cancel code. **New** | the sessions that wait for this user are inactive |
| Enter code (session). **New** | from the message: asks, then renews the active sessions of this user |
| Delete session | also the chained ones that start from it; all stop. For an IAM User the keychain entry goes first: if that is refused, nothing is deleted |
| Delete integration | the same |
| Start (session) | a chained session waits for the login or the code of its assumer |

- Editing an assumer does not restart the sessions that start from it; their next renewal uses the change.
- Logging out of an integration or an address, and the end of a login, stop the active chained sessions too.

## Snapshot

| | |
|---|---|
| code. **New** | the IAM User whose code is asked for, whether the last one was refused and how often, and whether one is being checked |

May stand beside a login that waits. The window shows the login first.

## Events

| Event | With |
|---|---|
| Saved. **New** | session, when the workspace and the keychain have it |
| Tested. **New** | session, passed, passed without the MFA code, or the error |
| Code needed. **New** | IAM User, when the first keys end, its active sessions. Once until the next code |
| Code accepted. **New** | IAM User: what was said about a new code is not true any more |
| Failed | about the form: also when the keychain refused |

## Errors. New

| Error | Kind |
|---|---|
| a code is needed | NotSignedIn |
| AWS refused the access keys | AccessDenied |
| the assumer may not assume the role | AccessDenied |
| the assumer itself is refused | AccessDenied |
| the login of the assumer lacks its role | AccessDenied |
| a user without keys in the keychain | WrongInput |

None holds a key, a key ID, a code or a text of AWS.

## `Iam` (inside `paguri_service`)

| Call | Gives |
|---|---|
| source (others) | keys of users and chained sessions; the rest is asked of the others |
| keep (session, access keys) | writes the entry anew |
| forget (session) | deletes it |
| confirm (session, code) | keys with the code, kept in the keychain |

A chained session asks the whole source for the keys of its assumer, so every kind can be one.

## `paguri_aws`

| | |
|---|---|
| keys of a user (access keys, device and code or none). **New** | 12 hours |
| keys of a role (keys, role, session name). **New** | 1 hour |

The credentials are given to the one request. The stand-in tells which key ID signed.
