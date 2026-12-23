# Results: Platform spikes

The answers are: works, works with a workaround, does not work, not tried. A cell says "not tried" until
someone did it on that desktop; what a program or a script did instead is under the table.

## What was used

| | macOS | Windows | GNOME | KDE |
|---|---|---|---|---|
| System | 27.3, Apple M6 | – | Ubuntu 26.04.1 arm64, GNOME Shell 50.1 | the same, Plasma and KWin 6.6.7 |
| Display | the real one | – | Wayland, headless | XWayland, headless |
| Drawn by | the GPU | – | Mesa 26.2.4 in software | Mesa 26.2.4 in software |
| Date | 2026-12-23 | – | 2026-12-23 | 2026-12-23 |

`gpui-kit` 0.13.0, `tray-icon` 0.29.0, `ksni` 0.3.9, `keyring` 4.2.0, `tokio` 1.55.0, Rust 1.100.1. The two
Linux desktops ran in one virtual machine without a GPU, driven by scripts and looked at in screenshots.
Nothing here says how smooth Linux is on a real computer.

On macOS a person also ran the three programs by hand on 2026-12-23 and reported that all three pass.
Windows, and Linux on a computer with a GPU, are not tried because they could not be checked yet.

## The interface (US1)

| Question | macOS | Windows | GNOME | KDE |
|---|---|---|---|---|
| It builds and draws the table | works | not tried | works | works with a workaround (1) |
| 200 rows scroll smoothly | works (2) | not tried | not tried (3) | not tried |
| The row under the pointer is highlighted | works (2) | not tried | works | not tried |
| Vietnamese, also while it is composed | works (2) | not tried | works: IBus Unikey, Telex (4) | not tried |
| Focus goes into the dialog and back | works (2) | not tried | works | works (5) |
| A call of two seconds does not freeze the window (FR-004) | works (5) | not tried | works | works (5) |

1. On Wayland the program ended with a segmentation fault as soon as it drew. So did `vkcube`, which has
   nothing of ours: it is Mesa's software Vulkan under a KWin without a GPU. OpenGL did the same. XWayland
   worked. **Decision**: none for the app; try KDE on Wayland again on a computer with a GPU.
2. By hand. Which input method was used was not written down.
3. It scrolls and the rows are right; "smooth" cannot be judged with software drawing.
4. "tieengs vieetj" gives "tiếng việt", underlined while it is composed.
5. Asked of the program by code in a temporary copy, not with mouse and keyboard: focus went field →
   dialog → field, and the counter that runs ten times a second went on (19 or 20 ticks in two seconds).

## The tray (US2)

| Question | macOS | Windows | GNOME with the extension | GNOME without it | KDE |
|---|---|---|---|---|---|
| Icon and window in one process | works | not tried | works | no icon, as expected | works |
| The app outlives its window | works | not tried | works | works | works |
| The menu opens the window again | works (1) | not tried | works | – | works |
| The menu and the icon change while it runs | works (1) | not tried | works | – | works |
| The app can tell that no tray is shown | – | – | works with a workaround (2) | works with a workaround (2) | works with a workaround (2) |

1. By hand.
2. `tray-icon` never fails when nothing shows its icon: it calls `ksni` with `assume_sni_available(true)`.
   **Decision**: ask D-Bus for `IsStatusNotifierHostRegistered` of `org.kde.StatusNotifierWatcher`, with
   the `zbus` 5 that `ksni` already brings. No such name, or `false`: no tray.

A process of its own for the tray (T007) has not been needed so far. Windows is still open.

## The keychain (US3)

| Question | macOS | Windows | GNOME | KDE |
|---|---|---|---|---|
| 8 KB is the same when another process reads it | works | not tried (1) | works, also after the service restarts | not tried (2) |
| Deleting it leaves nothing | works | not tried (1) | works | not tried (2) |
| A locked keychain | works (3) | not tried | works: asks to unlock; `NoStorageAccess` when it cannot (4) | not tried (2) |
| No Secret Service | – | – | works: `PlatformFailure` when the store is made | the same code |

1. `keychain.rs` and `tray-icon` pass `cargo check` for `x86_64-pc-windows-msvc`. The limit is 2,560 bytes
   an entry; the program splits 8 KB in four. **Decision**: use `set_secret`, not `set_password`: the
   second stores UTF-16, so only half as much text fits.
2. KWallet's Secret Service was not installed.
3. By hand. Whether macOS asked to unlock it or the program got an error was not written down.
4. The virtual machine could not show the question of gnome-keyring, so the error was seen, not the
   question.

## Baseline (SC-002)

| | macOS | Windows | GNOME | KDE |
|---|---|---|---|---|
| `window`: `main` to the first frame | 107–232 ms | not tried | 74–103 ms | not measured (1) |
| `window`: memory | 95–98 MB resident, 119–149 MB footprint | not tried | about 360 MB resident (2) | about 355 MB resident (2) |
| `tray`: memory | 92 MB resident, 92–110 MB footprint | not tried | not measured | not measured |

1. The temporary copy took 77–146 ms.
2. With the software drawing of Mesa in the process; not a baseline for a computer with a GPU.

## Left to do, by a person

- **Windows 11**: everything. From macOS the interface cannot even be checked: `gpui-pre` needs `llvm-rc`.
- **Linux with a GPU**: how smooth it is, and KDE on Wayland. On KDE also Vietnamese and the keychain.
