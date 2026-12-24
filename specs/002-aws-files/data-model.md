# Data model: Sessions and safe AWS files

## ProfileName

A name with at least one character, only letters `a–z A–Z`, digits and `. _ - / @ + :` (FR-006). Upper and
lower case differ, as they do for AWS tools. `default` always exists.

## Session

| Field | Kind | Rules |
|---|---|---|
| `id` | number, never used again | given by the workspace |
| `alias` | text | not empty; may repeat |
| `kind` | Single Sign-On, IAM Role Chained, IAM User | Single Sign-On has integration, account and role ([003](../003-sso-login/data-model.md)); 007 adds what the others need |
| `profile` | ProfileName | one of the workspace's profiles |
| `region` | text | not empty; only letters, digits and `-` |
| `pinned` | yes or no | |
| `state` | see below | not saved; inactive at start (FR-001) |

## State of a session

```mermaid
stateDiagram-v2
  [*] --> Inactive
  Inactive --> Pending: start
  Pending --> Active: keys written
  Pending --> Inactive: failed, stopped, or a later start with the same profile
  Active --> Active: renewed
  Active --> Inactive: stopped, refused, keys ended, or another took the profile
```

- Each start has a number. An answer that belongs to an older number is thrown away; so the later of two
  starts wins and a stopped start does not come back.
- A start with the profile of an **active** session leaves that one alone until the new keys are there. Both
  changes are then one write of the file. If the start fails, the first is still active.
- A start with the profile of a **pending** session ends that one at once.
- A new profile or region for an active session: stop, then start (FR-004). If the start fails or asks a
  question, the session is off.
- Deleting a profile gives its sessions `default`; an active one is stopped and started like any other change.

## Keys

`access_key_id`, `secret_access_key`, `session_token`, all secret, and `ends_at`. Never saved, copied or shown;
`Debug` prints the end only. A value with a line break or a control character is refused, so that keys cannot
add lines to the file.

- Renew at `ends_at − 10 min`, and not before `received + 1 min`.
- After a failure that may pass: pause 5 s, 10 s, 20 s … 5 min, until `ends_at`. Then the session stops, also when a renewal is
  still running. Only the first failure in a row is reported.
- Without a network: pause 5 s, 10 s, 15 s, and the session does not stop at `ends_at` (008).
- Keys that ended while the computer slept get one renewal, of 60 s at most, before the session stops.
- After a refusal: the session stops.
- A failure while starting ends the start; nothing is tried again.

## OwnedEntry

What Paguri wrote and has not taken out yet; saved in the workspace.

| Field | Meaning |
|---|---|
| `file` | the resolved path of the credentials file |
| `profile` | name of the entry |
| `lines` | SHA-256 of each line, in order, without its line ending |
| `added_newline` | the file did not end with a line break and got one |
| `created_file` | the file was not there |

If another entry of ours is still in the file when one is taken out, the marks are passed on, so that the order
does not matter: `created_file` to any of them, `added_newline` to the one that follows.

There is at most one for a file and profile. It is saved **before** the AWS file is written and removed
**after** the entry was taken out, so that a kill at any moment leaves either a record without an entry, which
is harmless, or both. For a renewal the record holds the hashes of the old and the new lines until the write
is done.

## Workspace

`version`, `next_id`, `default_region`, `profiles`, `sessions`, `owned`. The form is in
[contracts/workspace.md](./contracts/workspace.md).
