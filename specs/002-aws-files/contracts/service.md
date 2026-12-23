# Contract: `paguri_service`

The service runs Tokio on a thread of its own and owns the state. The window (004) and the tray (008) only send
commands and read events.

It is started with the folder of the workspace, the paths of the AWS files, and a function that gets keys for a
session. That function answers with keys or with one of two failures: **network** (try again) or **refused**
(stop), each with a sentence without secrets. 003 replaces the stand-in.

## Commands

| Command | Effect |
|---|---|
| Add, change, delete a session | a new profile or region restarts an active one; deleting stops it first |
| Add, rename, delete a profile | not `default`; deleting moves its sessions to `default` |
| Start (session, agreement or none) | see the states in [data-model.md](../data-model.md) |
| Stop (session) | takes the entry out; also ends a pending start |
| Listen | a new listener; it gets the state at once |
| Shut down | stops every session, then the thread |

Renaming a profile changes the name in all of its sessions; an active one restarts.

## Events

| Event | Content |
|---|---|
| Changed | all sessions with their states, profiles and region; also sent first to a new listener |
| Ask to replace | session, profile, each file with the path of its copy, and the agreement to send back |
| Stopped by another | the session that stopped, the one that took over, the profile |
| Failed | session or none, and an error |

The kinds of error are: network, refused, keys ended, entry changed by somebody else, file not understood, file
not readable, file not writable, file in use, workspace of a newer version, wrong input. A workspace that is not
understood is a file not understood. None holds a key, a token or a line of a
file.
