# Research: Tray and running in the background

Read on 2026-12-24: the source of `gpui-pre` 0.3.16, `gpui-component` 0.13, `tray-icon` 0.29, `ksni` 0.3.9 and `interprocess` 2.4.11, the results of
[001](../001-platform-spikes/spike/results.md), and what 002 to 012 built. **Nothing was tried yet**, and Windows has still never been run by hand (001).

## R1 · The app without a window

GPUI cannot hide a window on every system: `App::hide` does nothing on Windows and Linux. So closing destroys the window, and today all events are heard by the window.

- **Decision**: one listener for the whole life of the app, `Background` in `paguri_ui`. It keeps the last snapshot, feeds the tray, sends the notifications, opens the login page of AWS, and hands every
  event to the window if there is one. The window no longer listens itself.
- When only the person can go on (a login code, the window of a company, an MFA code, a question about a profile, the choice of a role), it opens the window, which shows the dialogs it has today.
- What failed without a window is kept and shown when the window opens, one message for each subject. So nothing is lost when the system shows no notifications.
- Search, section, sort, selection and a half-filled form go with the window. Size, place and sidebar are kept as before.
- **Alternatives**: a second listener beside that of the window (an event between opening and listening is lost or said twice); a minimized window everywhere (it stays in the taskbar and Dock, and FR-003 wants it only without a tray).

## R2 · The tray

- **Decision**: `tray-icon` 0.29 without default features, with `ksni`, as 001 found. Made on the main thread once the loop of GPUI runs. Its types stay in `paguri_ui::tray`.
- The menu is decided by a function without `tray-icon`: snapshot in, entries out. It is tested; the thin part that makes system entries is not.
- The menu is made anew when its entries change, and after every click: the system flips a check mark by itself, also when the start then fails.
- `&` marks a shortcut in these menus, so `&` in an alias is doubled.
- **Icon**: three drawings copied from `Tray.html`, in color. GPUI's own SVG renderer makes the pixels (`App::svg_renderer`; blue and red swapped, colors multiplied by alpha: undone by us), so no new dependency.
  macOS uses only their shape, as a template that follows the menu bar.
- **Open**: the drawing in color has light lines, `#d7dae0`. The taskbar of Windows 11 is light by default, where they can hardly be seen. The design shows a dark one only. To be looked at by hand; a second set would be a change of the design.

## R3 · Is there a tray?

- macOS and Windows: always. Linux: `IsStatusNotifierHostRegistered` on D-Bus, with `zbus` 5, as in 001.
- **Decision**: asked each time the window is closed, away from the main thread; the window waits for the answer and then goes or is minimized. An extension that is switched on later just works: `ksni` registers again when a host appears.
- The bar draws its own close button on Linux, which does **not** ask `on_window_should_close`; it needs `TitleBar::on_close_window` as well.
- "Says so once": the first time a window is minimized for this reason, ever. `window.json` remembers it. A notification, because the window is just going away, and the same message in the window.
- Without a service (the workspace is from a newer version) there is no tray, and closing quits as today.

## R4 · What the menu shows

- **Decision**: as `Tray.html`, with the order inside a group that of the workspace, as in the table.
- Card 2 of the design shows the sessions that a login stopped, without a check mark, in the first group. **Decision**: they stay there until they are started, logged out or deleted. Otherwise a session that is not
  pinned would vanish from the menu at the moment the person wants to click it (story 1, scenario 3).
- The service tells which these are. For addresses it knows already (012); integrations and IAM users get the same.
- The exclamation mark stays until the login or code is there. It wins over the dot. A login that will end soon but works is not one.
- A click does what a double-click in the table does. Sync syncs every integration, and is off without one.

## R5 · Waking up

| | Today | Problem |
|---|---|---|
| The clock is looked at every 10 seconds (002) | works on the three systems | macOS may slow the timers of an app without a window (App Nap) |
| The first failure after the end of the keys stops the session | | the network needs some seconds after waking: the session stops although nothing is wrong |
| Pauses grow to 5 minutes | | too long for "within a minute" |

- **Decision**: GPUI tells of waking on the three systems (`App::on_system_wake`); a command hands it to the service. The look at the clock stays and notices it too, by a jump of a minute or more.
- After waking, failures and running renewals are forgotten and everything due is asked for at once.
- For one minute after that, a failure that may pass does not stop a session.
- A clock turned back by a minute or more is treated the same: the time to renew could be hours away by the new clock. The time zone does not matter; all times are points in time.
- **Alternative**: only the look at the clock. Enough on paper; the signal costs one line and also wakes an app that naps.
- **Open**: App Nap itself. Renewals begin ten minutes before the end, so some delay does no harm. If the 24 hours of SC-002 show more, 011 switches it off in the app bundle.

## R6 · Without a network

- **Decision**: no network **does not stop a session**, also not when its keys end. The entry stays, tools say `ExpiredToken`, and the keys are new as soon as the network is back. **This changes FR-011 of 002**, "until the keys end"; agreed on 2026-12-24.
- **Why**: story 3 is "opens it and works on", also in a train without a network. `States.html` card 4 shows exactly that error in the terminal and says that Paguri renews on waking. Keys that ended open nothing.
- Every other failure that may pass (AWS busy, keychain locked) still stops the session at the end of its keys.
- **Alternative**: stop, as today. The person would start each session again after every longer outage.
- Between tries without a network: 5, 10, then 15 seconds. A try without a network costs almost nothing.
- **One message for each outage** (FR-005), not one for each session as today. It is said when an outage has lasted a minute, so that the seconds after waking say nothing. It stays until a try reaches AWS, then it goes away.
- The minute is measured with a timer that stands still during sleep, not with the clock.

### Logins of companies

012 cannot tell "no network" from "wants the person": both end after 15 seconds without a response. Without a network it would say "Your company wants you to log in again", which is wrong.

- **Decision**: before the browser is started without a window, `paguri_aws` sends an empty request to STS in the region of the session, for 5 seconds at most. Any answer will do, also a refusal. Without one that is "no network", and no browser is started.
- It goes the way of every other request, so also through a proxy. A connection of our own would fail behind one.
- Without STS there are no keys anyway, so nothing is refused that could have worked. Only AWS is contacted (constitution V).
- What it does not see: a company page behind a VPN that is not up yet. The minute after waking covers the usual case.

## R7 · Quitting

| | How the app is told | Works today? |
|---|---|---|
| Quit, ⌘Q, Ctrl Q | `on_app_quit` | yes |
| macOS: log out, shut down | `applicationWillTerminate`, the same callback | by reading, yes |
| Windows: log out, shut down | `WM_ENDSESSION` to a hidden window, the same callback; about 5 seconds | by reading, yes, also without a window |
| Linux: log out, shut down | `SIGTERM`; GPUI does not listen | **no** |

- **Decision**: on macOS and Linux the service listens for `SIGTERM`, `SIGINT` and `SIGHUP` with `tokio::signal` (a feature; its library is in `Cargo.lock` already). It does what Shut down does; the end of its events quits the app.
- If there was no time, the next start cleans up (002).
- The service waits at the end for work on the keychain. A keychain that asks the person would hold up quitting and the shutdown of the computer. **Decision**: `Runtime::shutdown_background` after the entries are removed.
- `QuitMode::Explicit` once there is a service: the last window does not end the app.

## R8 · One copy

A second copy does harm today: at its start it cleans up "what a killed Paguri left", which are the entries of the first.

- **Decision**: before anything else the program locks `instance.lock` in its data folder, with the lock of the standard library. The system frees it also after a kill.
- Who does not get it says "show" over a local socket (`interprocess`, as `docs/ARCHITECTURE.md` plans) and ends. The first copy opens its window.
- Unix: `paguri.sock` in the same folder, which only the user can open; an old file is replaced, which is safe under the lock. Windows: a named pipe with a name made from the folder.
- If the first copy is just quitting, it does not answer; the second tries both again for 10 seconds. After that the window says that Paguri runs already and does not answer.
- The folder is per user, and a development build has its own, so it can run beside an installed one.
- The socket knows one word. 009 adds questions, and decides then who may ask.
- **Known limit**: Windows and Wayland may refuse to bring a window to the front for another program; then it opens behind or blinks in the taskbar. To be looked at by hand.
- macOS starts an app bundle only once and tells it instead: `Application::on_reopen` opens the window. The same for a click on the Dock.

## R9 · Notifications

- **Decision**: those for logins and codes stay as they are (005, 007, 012). New: a failed or stopped session, and the network, when the window is closed or not in front.
- **Grouped** (FR-008): failures are collected for one second, then there is one notification for each integration, with the names. Sessions without an integration: for each address or IAM User, else for each session.
  A newer one replaces the older on macOS and Windows; on Linux GPUI cannot do that (005, R10).
- No failure of a notification can be seen (005, R10). The message in the window is always there.
- A click opens the window, also a new one.

## R10 · What the tests can reach

- GPUI's test platform has windows that close, and the notifications that were shown; it has no tray, no waking and no D-Bus. So those three are thin, and what follows from them is tested: menu entries, the command after waking, "no tray" given from outside.
- One copy: a test starts a second process, as `paguri_core/tests/processes.rs` does.
- `SIGTERM`: a test with a second process on Unix.
