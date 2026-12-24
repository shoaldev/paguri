# Research: Main window

Done on 2026-12-24. "Tried" means a throw-away program with `gpui-kit` 0.13.0 and its windows without a display, on
macOS, with 500 rows. It is not in the repository.

## R1 · The table

- **Decision**: `DataTable` of `gpui-kit`, with our own header cells, menu and `Enter`.
- **Why**: it draws only the visible rows, and brings arrows, Page Up and Down, Home and End, scrolling sideways and
  the roles for screen readers. A row can have the 42 px and the header the 34 px of the design.
- What was tried:

| Question | Answer |
|---|---|
| Double-click on a row | one event; the first click selects |
| Click on an icon in the row, with propagation stopped | the row is not selected and gets no double-click |
| Double-click on that icon | **two clicks**: it would start and stop. Only the first click may count |
| Arrow, then `Enter` | works, with `Enter` bound in the context `DataTable` |
| `Shift F10` while the table has the focus | **opens nothing**: the component listens inside the element that has the focus |
| Tab | the table is one stop between the buttons before and after it |
| A frame after the number of rows changed | 9 ms in a debug build |

- **Alternative**: a list of our own on `uniform_list`. More code for keys, scrolling and roles; only if `DataTable`
  gets in the way.

## R2 · The menu of a row

- **Decision**: one `PopupMenu` drawn by our view, opened both by right-click and by keyboard. Right-click selects the
  row first, so that menu and bar always mean the same session.
- Deleting from the menu closes the menu before the question opens. Otherwise the menu, when it goes, takes the focus from
  the question, and `Enter` starts the session behind it.
- Tried: opens at the pointer, with `Shift F10` and with the menu key; arrows and `Enter` choose; `Escape` closes; the
  focus goes back to the table. Selecting the row keeps the component's own, empty menu away.
- A Mac has no menu key; `Shift F10` works there.

## R3 · Sorting

- **Decision**: our own header: a click on the name sorts ascending, then descending, then not at all, with a small
  arrow while it sorts. Each name is a Tab stop.
- **Why**: the component sorts only by a click on its icon, always shows that icon and begins with descending. The
  design has the name alone.
- Without a sort the order is that of the workspace. Active sessions come first in every case. A session that is
  starting stays where it is until it is active.

## R4 · Where the rows are decided

- **Decision**: a function in `paguri_core`: sessions, section, search and sort in, positions out.
- **Why**: constitution I and II: tested without a window, and 010 adds its filters there.
- Search: every word must be found in alias, role, profile or region, so "shop admin" finds the admin role of Shop.
- The selection is the id of a session, not a row. After each snapshot the row is looked up again; a session that is
  no longer shown is not selected, because the bar must not act on something out of sight.

## R5 · Joining service and window

- **Decision**: a task of GPUI waits on the channel of `Commands::listen` and gives each event to the view. Tokio's
  channels need no Tokio runtime to wait on.
- Quitting: `App::on_app_quit` calls `Service::shut_down` and waits. GPUI gives futures 200 ms at the end, but runs the
  callback itself to its end, so the work is done there and not in the future. On macOS nothing after
  `Application::run` can be relied on.
- Until 008 closing the window quits, on macOS too (`QuitMode::LastWindowClosed`): without a tray there is no way back.

## R6 · What later specs make work

The spec says two things: all parts of the design are there (FR-001), and the menu leaves out what a later spec adds
(FR-004).

- **Decision**: the menu leaves it out. In the window it is drawn, but disabled, with the `.off` look of the design, and
  Tab skips it. So the layout is that of the design, and nothing seems to work that does not.
- Disabled until: Add Integration and Sync (005); Options, Change Named Profile and Change Region (006); Add Session
  (007); filter, columns, Open Web Console and the arrow of Saved segments (010).
- First run therefore offers two disabled buttons until 005 and 007. There is no release before them.
- Whether an integration is signed in is not in the snapshot; 005 adds the dot on its logo.
- **Delete Session works now**: the design has it, the command exists, and no later spec claims it for all sessions. It
  asks first, because a session made by hand cannot be brought back.

## R7 · A profile that is already in the AWS files

- 002 sends a question; the window that asks it is part of 006.
- **Decision**: until then a message says that the profile was not written by Paguri, names the file and says what to
  do. The window sends no agreement, so nothing is replaced.
- "Stopped by another" gets its message in 006 as well; here the rows show it.

## R8 · Messages

- **Decision**: the notifications of `gpui-kit`, bottom right, with our own content: icon, title, what to do, and a
  close button that is always visible. Theirs shows only under the pointer.
- Tried: a button in the content closes the message.
- They stand above the bar at the bottom, so that they do not cover its buttons.
- Errors stay. Warnings leave after 5 seconds, which is fixed in the component. A new message about the same session
  replaces the old one.
- The time until which keys work ("until 15:40" in the design) is not in the snapshot and needs the local time zone.
  008 is about that message; here it says "until its keys end".

## R9 · The title bar

- **Decision**: `TitleBar` of `gpui-kit`, 52 px high. It draws the three buttons on Windows and on Linux where the
  system does not, and moves the window. Its icons are replaced by those of the design.
- **macOS**: the system's three buttons are at the left and the design's at the right are not drawn, as in Coris. The
  mark and the name move to the right of them; 208 px has room for it.
- **Hidden sidebar**: not in the design. The mark and the button that brings the sidebar back stand at the left of the
  top bar.

## R10 · Size and place

- **Decision**: a file of its own, `window.json`, written by the window half a second after the last change and when it
  closes. It is not in `workspace.json`: that has one owner, the service, and each write takes the lock of the AWS files.
- A file that is missing or not understood means the defaults; it holds nothing worth an error.
- A place on a display that is gone, or larger than the display, is not used: the window is centered.
- The sidebar has the 208 px of the design and cannot be dragged. What is kept is whether it is shown.
- Smallest size 880 × 430, the smallest the design draws. The columns are 838 px wide: they fit without the sidebar;
  with it the table scrolls sideways, and the icon and the dot stay in place.

## R11 · Fonts, icons, logos

- The design uses Inter and JetBrains Mono. Neither can be expected on another computer, and with other fonts the columns
  do not fit. The design repository has no font files.
- **Decision**: put Inter (Regular, Medium, SemiBold) and JetBrains Mono (Regular) into the program with
  `add_fonts`, from the releases of their projects, with their license (SIL OFL 1.1) beside them. About 1.5 MB.
- **Alternative**: use them if installed, as Coris does. No download, but SC-002 would hold only on some computers.
- Icons are copied unchanged from `../paguri-design/icons` (Codicons, CC BY 4.0, named in a file beside them) and drawn in
  one color. The AWS logo and the mark have several colors, so they are drawn as images, as Coris draws its file icons.

## R12 · Samples

- **Decision**: a Cargo example, `cargo run -p paguri_ui --example samples`, as in 003 (R7): Cargo never puts it into the
  program, so no switch is needed to keep it out of a release.
- Its workspace **and its AWS files** are in `target/paguri-samples`, never in the home folder. Its keys are made up,
  come after a second, and one session is always refused, to show a failure.
- The samples are written with one change of the workspace: 500 commands would each write the file.

## R13 · The program

- Data in the user's configuration folder: `~/Library/Application Support/Paguri`, `%APPDATA%\Paguri`,
  `$XDG_CONFIG_HOME/paguri` or `~/.config/paguri`. A few lines with the standard library; no crate for it.
- A debug build uses `Paguri Dev` and another name in the keychain, so that it never meets the data of an installed one.
- When the service cannot start, for example because `workspace.json` is from a newer version, the window opens with the
  mark and the reason. A program started from the desktop has no terminal to say it in.
- Two copies at once are not handled: 008.
- Tried on macOS with an active session: quitting stops it, removes its profile and writes `window.json`.

## R14 · Building

- `gpui-kit` 0.13.0 does not build with `gpui-fast` 0.1.24, which the `Cargo.lock` of the 001 spike names: a feature is
  missing. 0.1.22, as in the lock file of Coris, builds. **Decision**: check that the new `Cargo.lock` has 0.1.22.
- `use gpui_kit::*` hides `#[test]`; name what a test module uses.
- Linux in CI needs the libraries that Coris installs there. Window tests need no display.
- **Open**: Windows. First task of the plan.
