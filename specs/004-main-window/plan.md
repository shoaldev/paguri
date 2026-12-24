# Implementation Plan: Main window

**Branch**: `feat/004-main-window` | **Date**: 2026-12-24 | **Spec**: [spec.md](./spec.md)

## Summary

The first program to start: the crate `paguri_ui` with the window, and the binary `paguri`. The window draws the
snapshots of `paguri_service` and sends it commands. Which rows are shown and in what order is decided in
`paguri_core`, without a window. A Cargo example fills the window with samples.

## Technical Context

**Language/Version**: Rust 1.100.1, edition 2024

**Primary Dependencies**: `gpui-kit` 0.13 in `paguri_ui` and nowhere else; for tests its feature `test-support`

**Storage**: `window.json` beside `workspace.json`: size and place of the window, sidebar shown or hidden

**Testing**: `cargo test`; rules in `paguri_core` without a window, interaction in windows without a display
(`#[gpui_kit::test]`); layout by eye against `../paguri-design/exports/Main.png`

**Target Platform**: macOS, Windows, Linux. The interface has not been built on Windows yet (001)

**Project Type**: desktop app

**Performance Goals**: 500 sessions scroll and filter without a visible delay (SC-001): under 16 ms a frame in a
release build

**Constraints**: the window never waits for the service, a file or AWS; no secret reaches it

**Scale/Scope**: one window; hundreds of sessions, a handful active

## Constitution Check

*Checked before research and again after design: no violation.*

| Principle | Holds? | How |
|---|---|---|
| I. Core crates without GPUI | yes | Only `paguri_ui` names `gpui-kit`; the binary calls one function of it. Search, order and sections are in `paguri_core`. |
| II. Core logic is tested | yes | The rows and `window.json` have unit tests; mouse, keyboard, selection and messages have window tests. None uses a network. |
| III. Secrets | yes | Snapshots and errors hold none (002, 003). Quitting stops the sessions, which removes their keys. |
| IV. AWS files | yes | Written by 002 only. The window never agrees to replace an entry (R7). The example uses AWS files of its own. |
| V. Honest about itself | yes | The window makes no request. |
| VI. Works like Leapp | yes | Layout, names and actions are those of the design. |
| VII. Libraries behind our types | yes | `paguri_ui` exports one function, with no GPUI type in it. |
| VIII. Simplicity | yes | Two crates that `docs/ARCHITECTURE.md` names, one new dependency. No theme switch, no saved columns, no trait. |

## Project Structure

### Documentation (this feature)

```text
specs/004-main-window/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md
├── contracts/window.md      # parts, keys, commands, messages
└── tasks.md                 # by /speckit-tasks
```

### Source Code (repository root)

```text
.github/workflows/ci.yml           # Linux libraries that GPUI needs
crates/
├── paguri_core/src/
│   ├── list.rs                    # section, search, order: which rows are shown
│   └── layout.rs                  # window.json
├── paguri_ui/
│   ├── assets/                    # icons, logos and fonts, with their licenses
│   ├── src/
│   │   ├── lib.rs                 # run(): opens the window, stops the service at the end
│   │   ├── window.rs              # the view: snapshot, selection, search; commands
│   │   ├── title_bar.rs           # the top bar
│   │   ├── sidebar.rs
│   │   ├── table.rs               # rows, header, menu of a row
│   │   ├── action_bar.rs          # the bar at the bottom
│   │   ├── messages.rs            # from a failure to a title and what to do
│   │   ├── widgets.rs             # buttons that several parts share
│   │   ├── theme.rs               # colors, sizes, fonts of the design
│   │   ├── assets.rs              # icons by name, also those the components ask for
│   │   └── tests.rs               # the user stories; inside, because they look at the view
│   └── examples/samples.rs        # the window with sample sessions
└── paguri/src/main.rs             # folders, keychain, service, window
```

**Structure Decision**: as in `docs/ARCHITECTURE.md`, which gets `window.json`, the version of `gpui-kit` as used,
and the fonts in the same change.

## Order and risks

1. **Windows first.** The first task is the two empty crates and a window that builds in CI on the three systems.
   `gpui-kit` has never been built on Windows here; if that fails, it is better known before the views exist.
2. Rows and `window.json` in `paguri_core`.
3. The window: stories 1 and 2, then 3 and 4, then messages.
4. By eye against the design, and by hand on a real display ([quickstart.md](./quickstart.md)).

## Complexity Tracking

Nothing to justify.
