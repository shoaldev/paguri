# Data model: AWS Single Sign-On in the app

Adds to [002](../002-aws-files/data-model.md) and [003](../003-sso-login/data-model.md).

## Integration (`workspace.json`)

| Field | Kind | Rules |
|---|---|---|
| `id`, `alias`, `start_url`, `region` | as in 003 | only `alias` can be changed |
| `remembered` | list | may be missing; empty unless the person logged out |

`Remembered`, one for each session: `account_id`, `role`, `profile` (one of the workspace's), `region`, `pinned`. Each account and role
once. It follows its profile when that is renamed, and goes to `default` when it is deleted.

Deleting an integration deletes its sessions and what it remembers.

## Session from an integration

Known by `integration`, `account_id` and `role` together. Its alias is the name of the account and cannot be edited;
profile, region and pin belong to the person.

## Changes of the workspace

Each is saved as a whole or not at all, and says which sessions went, so that the service can stop them.

| Change | In | Rules |
|---|---|---|
| sync | integration, account roles | [research R4](./research.md); uses and empties `remembered` |
| forget sessions (Logout) | integration | the sessions go into `remembered`, beside what is there |
| delete integration | integration | |
| rename integration | integration, alias | not empty |

## Login (memory; the keychain has the original)

| Field | Kind |
|---|---|
| `ends_at` | point in time of the current token |
| `extends` | whether there is a refresh token that AWS has not refused |

No token leaves `Sso` but on its way from a finished login into the keychain (R2), in a `secrecy` type.

## State of an integration (not saved)

```mermaid
stateDiagram-v2
  [*] --> SignedOut
  [*] --> SignedIn: the keychain has a login
  SignedOut --> LoggingIn: Sync, Log in, or a session starts
  SignedIn --> LoggingIn: Log in
  LoggingIn --> Syncing: allowed
  LoggingIn --> SignedOut: denied, too late, cancelled
  SignedIn --> Syncing: Sync
  Syncing --> SignedIn: done or failed
  Syncing --> LoggingIn: not signed in
  SignedIn --> SignedOut: the login ended
  SignedIn --> LoggingOut: Logout, Delete
  LoggingOut --> SignedOut
```

- LoggingIn that began while signed in and fails goes back to SignedIn: the old login still works.
- Syncing that answers "not signed in" logs in once, not again.
- Logout and Delete work in every state and cancel what runs.

What is shown:

| | Sidebar |
|---|---|
| signed in | green dot on the logo |
| signed out | empty circle on the logo |
| logging in, waiting for its turn, syncing, logging out | the turning icon in place of the dot |

The state is also in the name for screen readers and in the tooltip: never by color alone.

## The login that waits for the person

One at most: whose it is (an integration, or the one being added), and, once AWS gave it, the code and the address.

## When a login ends

| When | If a session of it is active | If none is |
|---|---|---|
| 15 minutes before, and it cannot be extended | "login ends", once for each login | nothing; "login ends" as soon as one becomes active |
| at its end, or refused by AWS | they stop, "login ended", once | only the dot changes |

A new login takes both messages away.
