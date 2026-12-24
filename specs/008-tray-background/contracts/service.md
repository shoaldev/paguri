# Contract: the service

Adds to [005](../../005-integrations/contracts/service.md), [007](../../007-chained-iam-sessions/contracts/service.md) and [012](../../012-iam-role-federated/contracts/service.md).

## Commands

| Command | Does |
|---|---|
| Woke. **New** | forgets failures and running renewals, and asks at once for the keys that ended or are about to end |
| Show. **New** | from a second copy: sends the event Show |

## Snapshot

`needs_login` and `stopped`, [data-model.md](../data-model.md).

## Events

| Event | With |
|---|---|
| No network. **New** | when the first keys of the active sessions end. Once for each outage, after a minute |
| Network back. **New** | only after No network |
| Show. **New** | nothing |
| Failed | not any more for a renewal without a network |

After the last event the channel closes: the service has stopped every session. The app then quits, if it does not already.

## Ending

Shut down, or on macOS and Linux `SIGTERM`, `SIGINT` or `SIGHUP`: stops every session, which removes the entries, and ends without waiting for the keychain or AWS.

## One copy (`paguri_service::instance`)

| Call | Gives |
|---|---|
| claim (folder) | **First**: hold it until the end; or **Shown**: the other copy was told, end now; or an error: it runs and does not answer |
| listen (commands) | each "show" becomes the command Show |

`claim` comes before `Service::start`, which cleans up the AWS files.

On the socket: the line `show`, answered with `ok`. Anything else is answered by closing it. A connection that says nothing is closed after a second and holds up no other.

## `paguri_aws`

| Call | Gives |
|---|---|
| reachable (region). **New** | whether STS answers an empty request within 5 seconds, whatever it says |

The source of federated sessions asks it before it starts a browser without a window. The stand-in for AWS answers it too.
