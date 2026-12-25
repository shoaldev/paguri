# Contract: service

| Command | |
|---|---|
| `Console { session, purpose }` | `Open` or `Copy`. Refused for an IAM User |
| `SetConsoleHours(hours)` | refused outside of 1 to 12 |
| `SaveSegment { name, filter }` | replaces the one with this name |
| `DeleteSegment(name)` | |

| Event | |
|---|---|
| `Console { session, purpose, address }` | works for 15 minutes for whoever has it; `Debug` hides it |
| `Failed { about: Console(session), .. }` | the console did not open; the session is as it was |

`Snapshot` gets `segments`, `console_hours` and `opening`: the sessions whose console is on its way.

## Requests to AWS

`POST https://signin.aws.amazon.com/federation`, `User-Agent: Paguri`, form: `Action=getSigninToken`, `Session` as JSON with `sessionId`, `sessionKey`, `sessionToken`, and `SessionDuration` in seconds.
The answer: `{"SigninToken": "…"}`. 4xx with a length: once more without. 4xx without: refused. 429 and 5xx: busy.
