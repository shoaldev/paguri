# Quickstart: Tray and running in the background

Tests, without a network, a tray and a display: `cargo test --workspace`. With invented sessions: `cargo run -p paguri_ui --example samples`. The app with the data of a development build: `cargo run -p paguri`.

For notifications on macOS use the app bundle of [005](../005-integrations/quickstart.md). With AWS only the personal account, **never a company's**. Copy `~/.aws` first.

## First: what reading could not answer

Before the code that depends on it (research R2, R7, R8). Write the answers into `research.md`.

| | macOS | Windows | GNOME | KDE |
|---|---|---|---|---|
| The icon in its three states, on a light and a dark bar | | | | |
| The menu changes while it is open | | | | |
| The callback for quitting runs at log out and shutdown, with no window open | | | not used | not used |
| `SIGTERM` comes at log out, before the display is gone | not used | not used | | |
| A window opened for a second copy comes to the front | | | | |

## By hand

What should happen is in [contracts/window.md](./contracts/window.md).

| | Expected | Result |
|---|---|---|
| Menu and icon beside `../shoal-design/paguri/exports/Tray.png` | same entries and order | |
| Close the window; start, stop and switch from the menu (story 1) | works; the window stays closed | |
| A session whose login ended, from the menu | the browser and the window with the code; then active | |
| An alias with `&` and with Vietnamese letters | shown as written | |
| Close and open the window 50 times; look at the memory | no growth after the first few | |
| Sleep for more than an hour, wake up with a network, 20 times (SC-001) | `aws sts get-caller-identity` works within a minute, each time | |
| The same with a federated session | the same | |
| Sleep, wake up without a network, wait five minutes, switch it on | one message, no "log in again"; the keys are new within a minute; the message goes | |
| Take the network away for ten seconds during a renewal | nothing is said | |
| Turn the clock back by two hours; change the time zone | renewed at once; nothing | |
| Quit; log out; shut down, each with five active sessions (SC-003) | no entry in `~/.aws` afterwards, before Paguri is started again | |
| The same while the keychain asks for its password | does not hang | |
| Kill it (`kill -9`), start it | the entries are gone | |
| Start it twice; twice at once; while the first one quits | one copy; its window is in front; the active sessions go on | |
| GNOME without the extension: close the window twice | minimized; said once | |
| Notifications switched off in the system; a session fails with the window closed; open it | the message is there | |
| Three sessions of one integration fail together | one notification | |
| 24 hours with five active sessions, the window closed (SC-002) | no missed renewal, no growth | |

For the 24 hours, every ten minutes; nothing secret is written:

```sh
while sleep 600; do
  date; ps -o rss= -p "$(pgrep -x paguri)"
  for p in a b c d e; do aws sts get-caller-identity --profile "$p" >/dev/null 2>&1 || echo "$p failed"; done
done | tee /tmp/paguri-24h.txt
```
