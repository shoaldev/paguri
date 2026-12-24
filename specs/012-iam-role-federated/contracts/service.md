# Contract: the service

Adds to [005](../../005-integrations/contracts/service.md) and [006](../../006-named-profiles/contracts/service.md).

## Commands

| Command | Does |
|---|---|
| Add federated session (alias, profile, region, url, role, provider). **New** | checks; adds it with its address and profile |
| Edit federated session (session, the same). **New** | the same; restarts it if it is active and more than the alias changed |
| Use role (session, role, provider). **New** | saves both, starts the session |
| Add address (url), Edit address (address, url), Delete address (address). **New** | as in the [data model](../data-model.md) |
| Log out of address (address). **New** | stops its sessions, ends its browser, deletes its browser profile |
| Log in to address (address). **New** | opens the window; then renews its active sessions, and starts again those that stopped because the login had ended |
| Continue login. **New** | the person has logged in: closes the window, gets the response, goes on with the sessions that wait |
| Show the login window. **New** | opens the address again in the browser of the waiting login, in front |
| Start (session) | a federated session logs in first if needed (research R6) |
| Cancel login | also for an address: the window closes, the sessions that waited are inactive |

## Snapshot

| | |
|---|---|
| addresses. **New** | each with its state (logged out, logged in, busy) |
| window. **New** | the address whose login waits, and whether it waits for the person or Paguri gets the response. Never at the same time as the login of an integration |

## Events

| Event | With |
|---|---|
| Choose role. **New** | session, the roles the login includes |
| Login needed. **New** | address, when the first keys end, its active sessions. Once until the next login |
| Failed. **Changed** | can be about an address, or about the form of a session |

- Cancel gives no Failed, nor does a window that was closed without a login. Continue without a login does, and so does a window that closed by itself.
- Deleting an address that is in use gives Failed about it, with the names of the sessions.
- No event, error or log holds a response, an account number, an address or a name from it. "Choose role" is the one exception for account numbers: it goes to the window, not to a log.

## `Browser` (inside `paguri_service`)

The only place that knows how a browser is started and how the response is taken (research R1).

| Call | Gives |
|---|---|
| open (url, folder) | an ordinary small window, 500 × 700, without tabs; closes when a login is on its way to AWS (research R13). Tells when its browser has ended and why, where the system does (research R2) |
| response (url, folder, time) | without a window: the response, nothing in time, or the folder is in use |
| show (url, folder) | the address again, in front, in the browser of `open` |
| forget (folder) | ends its browser and deletes the profile |

The first two can say that there is no browser. Dropping either ends its browser. The service gets it from outside, so tests answer in its place.

- Only a POST to a SAML address of AWS counts (research R8). That request is dropped, so AWS gets the response from Paguri alone. Of what the window sends to AWS only the host and the number of bytes are seen.
- The browser gets no switch that hides how it was started.

## `paguri_aws`

| | |
|---|---|
| Login response. **New** | made from the form; lists its roles |
| keys with SAML (role, provider, response). **New** | takes the response, so it cannot be used twice; one hour |
