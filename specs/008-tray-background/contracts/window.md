# Contract: tray, window and notifications

Labels and drawings: `../shoal-design` at `d9727a1`, `Tray.html` and `States.html`, cards 2 and 3. Adds to [004](../../004-main-window/contracts/window.md),
[005](../../005-integrations/contracts/window.md) and [012](../../012-iam-role-federated/contracts/window.md).

## Tray menu

| Entry | Click |
|---|---|
| ✓ Shop Production · ReadOnlyAccess | stops it |
| Shop Staging · PowerUserAccess (stopped by a login) | starts it: the login first |
| — | |
| Billing Audit (pinned) | starts it; stops it while it starts |
| — | |
| Show Paguri | opens the window or brings it to the front |
| Sync | syncs every integration; off without one |
| Options…, on Windows Options | the window with the Options dialog |
| — | |
| Quit Paguri | quits without a question |

Tooltip of the icon: "Paguri", "Paguri: 2 sessions active", "Paguri: login ended".

## Closing the window

| | |
|---|---|
| a tray is shown | the window goes, the app runs on. macOS: also a click on the Dock brings it back |
| none is shown | the window is minimized |
| there is no service | the app quits |

## When the window opens by itself

A login code of AWS, the login window of a company, the question for an MFA code, the question about a profile, the choice of a role. Each shows the dialog it has today.
The page of AWS is opened in the browser once for each code, also when the window is closed and opened again.

Never for a renewal: that only notifies (007, 012).

## Messages

| When | | Title | Text |
|---|---|---|---|
| no network for a minute | warning, stays until the network is back | No connection to AWS | Active sessions work until 15:40. Paguri keeps trying. |
| the same, the keys have ended | | the same | The keys of your sessions ended. Paguri gets new ones when the network is back. |
| nothing shows the icon, once ever | information, stays | No tray on this desktop | Closing the window minimizes it, and Paguri runs on. On GNOME an extension for AppIndicator shows the icon. |
| a second copy got no answer | in place of the content | Paguri cannot start | Paguri runs already and does not answer. End it, then start it again. |

"No network, renewing" of 004 is replaced by the first line.

## Notifications

| When | Title | Text | Buttons |
|---|---|---|---|
| login ends, login ended, login needed, code needed | as before | | |
| one session failed or stopped by itself | title and text of its message | | |
| several of one integration | Example Corp: 3 sessions need you | Shop Production, Shop Staging and Data Platform | |
| no network; no tray | title and text of the message | | |

- The last three rows only while the window is closed or not in front. What the person did themselves in the window is said there.
- One for each integration at a time. It is taken back when its reason is gone, where the system can.
- A click opens the window; a button does what it does today.
- No key, code or address of a login page.
