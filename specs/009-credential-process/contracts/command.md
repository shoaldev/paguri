# Contract: the command and the socket

## `paguri session generate <number>`

| | |
|---|---|
| Success | one JSON object and a line break on the standard output, nothing else; exit code 0 |
| Failure | one sentence on the error output, nothing on the standard output; exit code 1 |

```json
{"Version":1,"AccessKeyId":"ASIA…","SecretAccessKey":"…","SessionToken":"…","Expiration":"2026-12-24T15:40:00Z"}
```

It never starts the app, opens the browser, asks anything, makes a folder or writes a file. The same for every other use of `paguri session`. It ends after 25 seconds at most.

| When | Sentence |
|---|---|
| nobody listens | Paguri is not running. Open it and start the session, then try again. |
| the session is not active | Shop Production · ReadOnlyAccess is not active. Start it in Paguri, then try again. |
| no such session | Paguri does not have this session any more. Start one with this profile, then try again. |
| the keys ended, no network | The keys have ended and Paguri cannot reach AWS. Try again when the network is back. |
| the keys ended, another failure | The keys have ended and there are no new ones. Paguri says why. |
| no answer in time, or one that is not understood | Paguri does not answer. Try again, or quit it and open it again. |
| Windows: the pipe is not of Paguri | Another program answers in place of Paguri. Restart the computer, then try again. |
| other arguments | Use: paguri session generate <number> |

No sentence has a key, a token or an address of a login page.

## On the socket

Adds to [008](../../008-tray-background/contracts/service.md). One question for each connection, one line, 64 bytes at most. Lines of other versions of Paguri must keep working while an update is running, so these do not change.

| Question | Answer |
|---|---|
| `show` | `ok` |
| `keys 12` | `ok ` and the JSON object, or `no ` and the sentence |
| anything else, or another user | closed |

A question has to arrive within a second. Waiting for keys holds up no other connection.

## The service

| Command | Does |
|---|---|
| Set method. **New** | stops every session that runs or starts, then keeps the method. The same method: nothing |
| Hand out (number). **New** | answers as `data-model.md` "Answer to a question for keys" says |

The snapshot has the method. A start with `credential-process-method` fails, and asks AWS for nothing, when the program is not where it was or its path cannot be used.
