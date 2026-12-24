# Research: AWS Single Sign-On in the app

Done on 2026-12-24. "Read" means in the source of the version in `Cargo.lock`, not run.

## R1 · Who does the work

- **Decision**: `paguri_service` runs logins, syncs and logouts, beside the sessions it runs already. `Config` gets the
  `Sso` of 003 in addition to the source of keys. The window sends commands and draws the snapshot.
- **Why**: a login that ends stops sessions, and a session that starts may need a login. With one owner both are decided
  in one place, and the tray (008) gets them without work.
- The source of keys stays: the tests of 002 answer there, and 007 adds its kinds of session to it.
- Work that waits for AWS or the keychain runs beside the loop of the service and sends its result to it, as keys do
  today. An answer to work that was cancelled is dropped.
- **Alternative**: let the window call `Sso`. Constitution I forbids it.

## R2 · Adding an integration

- **Decision**: nothing is saved until AWS has given a code. A code proves that the address and the region are right.
  Until then the form stays open and shows what is wrong; after it the integration is in the workspace, signed out
  until the person allows access.
- **Why**: the design shows "No portal at this address" in the form, but "Sync the integration to try again" after a
  timeout, so by then it must exist.
- Alias, form of the URL and region are checked in the window with the rules of `paguri_core`, before any request.
- `Sso` therefore signs in to an address, and keeps the result for an integration in a second call: when the login
  begins there is no id yet to name the entry in the keychain.
- Two integrations may have the same start URL. They have their own login and their own sessions.

## R3 · One login at a time

- **Decision**: one login waits for the person; others wait in a queue. Cancel, also by closing the login window, ends
  the one shown and empties the queue.
- **Why**: Sync in the top bar may need several logins, and two codes on the screen cannot be told apart in the browser.
- Syncs of integrations that are signed in run side by side. A second Sync of a busy one does nothing.
- After every login the integration is synced (FR-002). A session that waited for the login starts at once and does not
  wait for the sync.

## R4 · Recognizing a session

- **Decision**: a function in `paguri_core` takes the list of roles and changes the workspace in one step. Key:
  integration, account number, role name (FR-003).

| | |
|---|---|
| In both | keeps id, profile, region and pin; gets the account name of today as alias |
| Only in AWS | new, at the end, sorted as AWS roles are in 003; profile `default`, default region |
| Only here | goes; if active, it stops |
| Twice in the list | once |

- The whole list is fetched first. A failure on the way, or a file that cannot be written, changes nothing (story 2.4).
- An empty list is an answer, not a failure: the sessions go and "No roles found" says why.
- `AccountRole` moves from `paguri_aws` to `paguri_core`, because the function needs it. No second type.
- What Leapp does with settings and with removed roles is not in its documentation; the design and the spec decide.

## R5 · What Logout remembers

- **Decision**: the integration in `workspace.json` keeps, for each session it had, account, role, profile, region and
  pin. The next sync uses the list and empties it.
- Renaming or deleting a profile changes the list as it changes sessions; otherwise a sync would bring back a profile
  that is gone.
- Logging out twice forgets nothing: sessions are added to the list, and only a sync empties it.
- A role that a sync removed, or a session that the person deleted, is not remembered.
- The version of the file stays 1 and the field may be missing: no version of Paguri has been released.

## R6 · When has a login ended?

AWS gives an access token with an end, and perhaps a refresh token (003, R2: still open with a real account). The
[documentation](https://docs.aws.amazon.com/singlesignon/latest/userguide/configure-user-session.html) says a session lasts
8 hours by default, 15 minutes to 90 days; it is silent about these tokens. Both cases must work:

| Known | Then |
|---|---|
| the token works, and can perhaps be extended | signed in |
| 15 minutes before its end, a session is active | try to extend. If AWS refuses: the notification, with the end |
| extending fails for a reason that may pass | signed in; again after the pauses of 002 |
| its end has come and AWS refused to extend it, or never could | ended |
| AWS answers "not signed in" to a request with it | ended, for example ended by an administrator |

- **Decision**: `Sso` extends 15 minutes before the end instead of 10, so that notification and extending share one
  limit. A refusal removes the refresh token from the keychain, so that it is not tried again.
- Without a network the login does not end: the sessions work until their own keys end (002).
- "Not signed in" that belongs to an older login must not end a newer one.
- The clock is looked at every 10 seconds, as for keys, so a computer that slept is no special case.
- At the start the service reads the keychain, without a request, to know who is signed in.
- Keys already handed out are valid at AWS until they end, up to 12 hours. Stopping takes them out of the file (002).

## R7 · Starting a session whose login ended

- **Decision**: ask for keys as always. If the answer is "not signed in", log in, then ask once more. If that is refused
  too, the start fails.
- **Why**: the state that is shown may be old; the answer of AWS is not. Only one more try, so that no loop of browser
  pages can begin.
- The session is busy meanwhile. Cancel makes it inactive without a message. Renewing never opens the browser: nobody
  may be there.

## R8 · Logout and Delete

- **Decision**: both first cancel what runs for the integration and stop its sessions, then sign out as in 003, then
  change the workspace.

| Signing out | Logout | Delete |
|---|---|---|
| works | sessions go and are remembered | integration and sessions go |
| AWS cannot be told | the same, with a message | the same, with a message |
| the keychain cannot remove the login | nothing goes; a message | nothing goes; a message |

- **Why the last row**: a login that nobody can find any more must not stay in the keychain.
- Only Delete asks first (FR-005).
- AWS ends the login on its side
  ([Logout](https://docs.aws.amazon.com/singlesignon/latest/PortalAPIReference/API_Logout.html)). Whether a second
  integration with the same start URL loses its login too is not documented; if so, R6 handles it.

## R9 · Edit

The menu of the design has Edit. Confirmed on 2026-12-24 and added to the spec (FR-009).

- **Decision**: Edit changes the alias. URL and region are shown and cannot be changed.
- **Why**: another address is another list of accounts, and the login and the sessions belong to the old one. Delete
  and Add say that more honestly.

## R10 · System notifications

- **Decision**: those of GPUI (`show_system_notification`), sent by `paguri_ui` when the service says that a login ends
  or ended. `docs/ARCHITECTURE.md` named `notify-rust`; it is not added.
- **Why**: buttons and the answer to them work through one call on the three systems, an answer arrives on the thread
  of the window, and tests can read what was shown. GPUI uses `notify-rust` on Linux itself. Read in `gpui-pre` 0.3.16:

| | macOS | Windows | Linux |
|---|---|---|---|
| Needs | an app bundle, and the person's permission | an identity, set at the start | a notification service |
| Without it | **nothing appears, without an error** | nothing | nothing |
| A newer one replaces the older | yes | yes | no |
| Can be taken back | yes | yes | no |

- `cargo run` is no app bundle, and there are no installers before 011. **Decision**: the window always shows the same
  message, with the button Log in. The notification is an addition; nothing depends on it.
- Notifications name the integration and the sessions, never a code or an address.
- **Open**: whether a bundle made by hand and signed ad hoc gets the permission on macOS. First task of the plan; the
  steps are in [quickstart.md](./quickstart.md).

## R11 · The time in a message

- "login ends at 18:30" needs the time zone of the computer, which the standard library does not know.
- **Decision**: `jiff` 1.1, only in `paguri_ui`. It is in `Cargo.lock` already, brought by `gpui-kit`.
- **Alternative**: "ends in 15 minutes". Wrong as soon as it is read later, and not what the design says.

## R12 · The form and the login window

- Dialog, input and `Select` of `gpui-kit`. `Select` can be searched, which 34 regions need.
- **Regions**: a list in `paguri_core`, from the
  [regions of IAM Identity Center](https://docs.aws.amazon.com/singlesignon/latest/userguide/regions.html): 17 enabled by
  default, 17 to opt in. The page does not say that it is complete. Asking AWS for a list needs a login first.
  006 uses the same list. The default region of the workspace is chosen at first.
- Integration type is drawn with its only value and cannot be opened: other kinds are out of scope.
- The browser is opened by the window with `open_url` of GPUI, once for each new code, and again on "Open the page
  again". `open` stays a dependency of the example of 003 only.
- The login window follows the snapshot: it is there while a code is. It has no state of its own, so a login that ends
  in the browser closes it.
- A click outside does not close either dialog: a mistyped click would throw away the form or the login.

## R13 · Tests and samples

- Service: the stand-in for AWS of 003 behind a real `Sso`, a keychain in memory, a clock that the test moves.
- Window: the same; the tests of GPUI tell which address was opened and which notification was shown, and can press its
  button.
- The samples get the stand-in too, so that adding, logging in and syncing can be tried without an account. "Allowed"
  comes by itself after some seconds. The page that opens is `https://example.com`, which belongs to nobody.
- The command of 003 stays, for the question that is open there, and uses the new commands.
