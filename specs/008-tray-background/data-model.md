# Data model: Tray and running in the background

Adds to [002](../002-aws-files/data-model.md), [005](../005-integrations/data-model.md) and [012](../012-iam-role-federated/data-model.md). `workspace.json` does not change.

## State of a session. Changed

| Active, and | Then |
|---|---|
| the keys end, and the last try found no network | **stays active** without working keys, and tries on (research R6). Before: stopped |
| the keys end, after another failure that may pass | stops, as before |
| the computer woke up less than a minute ago | a failure that may pass does not stop it; after the minute there is one more try |
| AWS refuses | stops, as before |

## Pauses between tries

| Failure | Pause |
|---|---|
| no network | 5, 10, then 15 seconds |
| others that may pass | as in 002: doubled, 5 minutes at most |

Waking up, or a clock that jumped by a minute or more in either direction, sets the failures to none.

## Outage. New, only in memory

```mermaid
stateDiagram-v2
  [*] --> Online
  Online --> Waiting: a renewal finds no network
  Waiting --> Told: one minute, and a session is active
  Waiting --> Online: a try reaches AWS, or no session is active
  Told --> Online: the same, and the message goes away
```

A start that finds no network fails with a message of its own, as before, and is no outage. An answer of any kind from AWS ends one.

## Snapshot. New fields

| Field | |
|---|---|
| `needs_login` | a session is active or in `stopped`, and its integration, address or IAM User needs a login or a code; until it is there, the person logs out, or no such session is left |
| `stopped` | sessions that stopped for want of a login or a code. One leaves when it is active again, or its integration or address is logged out or deleted, or it is deleted itself |

## Menu of the tray. New, from the snapshot

| Group | Which | Check mark |
|---|---|---|
| 1 | active sessions, then those in `stopped` | active ones |
| 2 | pinned sessions that are not in group 1, also while they start | none |

Each in the order of the workspace. A group without sessions has no separator. Name: the alias; for a session of an integration also the role.

## Icon. New

| State | When, the first that fits |
|---|---|
| Login ended | `needs_login` |
| Active | a session is active |
| Idle | else |

## Missed messages. New, only in memory

What failed while no window was open: one for each subject (session, integration, address), the newest. Given to the next window. One whose subject got its login or code meanwhile is dropped.

## `window.json`. New field

| Field | |
|---|---|
| `told_no_tray` | the person knows that nothing shows the icon. Missing means no |

## Files beside `workspace.json`. New

| File | |
|---|---|
| `instance.lock` | empty; locked while the app runs |
| `paguri.sock` | macOS and Linux; the socket of the app that runs |
