# Contract: the service

Adds to [002](../../002-aws-files/contracts/service.md) and [003](../../003-sso-login/contracts/sso.md).

## Commands

| Command | Does |
|---|---|
| Add integration (alias, URL, region) | checks, logs in, adds it when AWS gives a code, then syncs. **Changed**: 003 only added it |
| Rename integration (integration, alias) | |
| Sync (integration) | logs in if needed; brings accounts and roles in as sessions |
| Log in (integration) | also when still signed in; then syncs |
| Cancel login | the one that waits, and those behind it |
| Log out (integration) | stops and removes its sessions, remembers their settings, ends the login |
| Delete integration (integration) | the same, and the integration goes |
| Start (session) | logs in first if AWS says that nobody is signed in |

"Sync all" is one Sync for each integration, sent by the window.

## Snapshot

| | |
|---|---|
| integrations | each with its state: signed out, signed in, busy. **Changed** |
| login | none, or whose it is and the code with its address |

## Events

| Event | With |
|---|---|
| Failed. **Changed** | what it is about: a session, an integration, the integration being added, or nothing; the step for an integration (login, sync, logout); the error |
| Login ends | integration, when, how many active sessions |
| Login ended | integration, the sessions that stopped; only if there were some |
| No roles | integration |

- A login that fails gives one Failed about the integration, not one for each session that waited.
- Cancel gives no event but the snapshot.
- A session that stops because the login ended has no Failed of its own.

## `Sso`

| Call | Change |
|---|---|
| sign in | takes URL and region; gives the sign-in back instead of keeping it |
| keep (integration, sign-in) | new |
| login (integration) | new: the end, and whether it can be extended; reads only the keychain |
| extend (integration) | new: extends if the end is within 15 minutes; gives the login |
| roles, keys, sign out | as before |

## Kept from earlier

- No event, snapshot or error holds a token or a key. The code in the snapshot is for the person to compare; it is not
  written to a log.
- The caller opens the browser, with an `https://` address only.
