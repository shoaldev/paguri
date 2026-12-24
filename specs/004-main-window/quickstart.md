# Quickstart: Main window

```sh
cargo run -p paguri_ui --example samples          # the ten sessions of the design
cargo run -p paguri_ui --example samples -- 500   # many
cargo run -p paguri_ui --example samples -- 0     # first run
```

The samples have their own workspace and AWS files in `target/paguri-samples`; `~/.aws` is not touched. Keys come after a
second. "Data Platform" is always refused.

The program itself, with the data of a development build:

```sh
cargo run -p paguri
```

Tests, without a display or a network: `cargo test --workspace`.

## To check by hand

What the window does is in [contracts/window.md](./contracts/window.md).

| | Expected | Result |
|---|---|---|
| Ten samples beside `../paguri-design/exports/Main.png` (SC-002) | same layout, labels, colors | macOS, picture of the window: same, but for what R6 and R9 say; the menu has the rows of the component |
| First run beside `States.png`, card 1 | same; the two buttons are disabled | macOS, picture of the window: same |
| Start and stop by double-click, icon, menu, bar | busy, then green and at the top | |
| Double-click on the icon | starts, and does not stop | |
| The same with the keyboard alone, then find a session (SC-003) | the focus is always visible | |
| 500 samples in a release build: scroll, type (SC-001) | no visible delay | measured in a debug build on macOS: rows decided in under 1 ms, a frame in 9 to 14 ms; not tried by hand |
| Vietnamese in the search | as typed | |
| Start "Data Platform" | a message that stays until closed | |
| Smallest size; without the sidebar; another display scale | nothing overlaps or is cut without "…" | |
| Move, resize, maximize, hide the sidebar, start again | as it was | |
| The same after unplugging the display it was on | centered on another | |
| Close the window with an active session | gone from `target/paguri-samples/.aws/credentials` | macOS: gone after quitting (tried with a program that quits by itself) |
| A `workspace.json` with a higher version, `cargo run -p paguri` | the window says why | |

On macOS, Windows and Linux; Windows and Linux with a GPU are still open from 001.
