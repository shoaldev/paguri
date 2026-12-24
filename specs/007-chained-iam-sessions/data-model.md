# Data model: IAM Role Chained and IAM User

Adds to [002](../002-aws-files/data-model.md) and [012](../012-iam-role-federated/data-model.md).

## Session, kind `iam-role-chained`

| Field | Rules |
|---|---|
| `assumer` | a role of an integration (integration, account, role) or the number of a session. The integration exists; the session exists and is federated or an IAM User |
| `role_arn` | as in 012. Any account |
| `role_session_name` | may be missing; else 2 to 64 letters, digits and `_ + = , . @ -` |

The session of the role need not exist: a logout or a sync may have removed it (research R2). The table shows the last part of the role ARN.

## Session, kind `iam-user`

| Field | Rules |
|---|---|
| `mfa_device` | may be missing; else `arn:aws:iam::<12 digits>:mfa/<name>`, or a serial number: 9 to 256 letters, digits and `_ + = / : , . @ -` that does not begin with `arn:` |

No key and no key ID.

## Access keys. New, typed and in the keychain

| Field | Rules |
|---|---|
| ID | `AKIA` and capital letters or digits, 16 to 128 characters. `ASIA` is refused: those keys end |
| secret | not empty, no spaces or control characters |

`secrecy` types, no `Debug` text. A space around a pasted value is dropped.

## Keychain entry `session-<number>`. New

| Field | |
|---|---|
| access keys | always |
| device, keys, end | after an accepted code. Not used with another device or within 15 minutes of the end |

New access keys remove the second line.

## Draft. New, only in memory

Alias, profile, region, and one of

| Kind | |
|---|---|
| Federated | url, role, provider |
| Chained | assumer, role, role session name |
| IAM User | device |

## Changes of the workspace

Each is saved as a whole or not at all.

| Change | Rules |
|---|---|
| add a draft | adds profile and address if they are new |
| edit a session with a draft | the same kind; keeps number and pin |
| delete a session | with the chained sessions that start from it. Gives all of them |
| delete an integration | with its sessions and the chained ones that start from its roles |
| log out, sync | chained sessions stay |

## Code of an IAM User

```mermaid
stateDiagram-v2
  NoCode --> Asked: start, or Enter code
  Asked --> Checked: Confirm
  Checked --> Asked: refused
  Checked --> Kept: keys, written to the keychain
  Asked --> NoCode: cancelled
  Checked --> NoCode: cancelled, or another failure
  Kept --> NoCode: 15 minutes before the end, new access keys, another device
```

One user is asked for at a time; the others wait.
