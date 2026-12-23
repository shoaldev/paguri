# Research: Platform spikes

What was found by reading, before any code, on 2026-12-23. The spikes confirm or correct it.

## R1 · Interface library

- **Decision**: `gpui-kit` 0.13, the version Coris uses.
- **Why**: Coris already ships with it on macOS and Linux, so a problem met there is likely solved. It pins the matching GPUI and gpui-component.
- **Alternatives**: `gpui-kit` 1.1 (2026-12-21), newer than what Coris runs; `gpui` 0.3 from crates.io with `gpui-component` 1.1, two versions to keep in step.
- **Open**: Coris does not build for Windows. Whether 0.13 is good enough there is a question of this spike.

## R2 · Tray

- **Decision**: `tray-icon` 0.29 without default features, with `ksni`.
- **Why**: one crate for the three systems. Its default on Linux needs GTK 3 and libappindicator, and a GTK main loop next to GPUI's; `ksni` speaks D-Bus directly. `cargo tree` for Linux shows no GTK with this choice.
- **Alternatives**: forks of GPUI with a tray (ties the app to a fork); a tray in a process of its own (the fallback).
- **Open**: on macOS and Windows the icon has to be made on the main thread, which GPUI's loop owns. GNOME shows such icons only with an extension.

## R3 · Keychain

- **Decision**: `keyring` 4.2 with its default stores.
- **Why**: macOS Keychain, Windows Credential Manager and Secret Service behind one interface.
- **Open**: Windows limits an entry to 2,560 bytes, less than an AWS token may need. The spike splits a value of 8 KB.

## R4 · Tokio beside GPUI

- **Decision**: a Tokio runtime on a thread of its own, joined to GPUI by channels.
- **Why**: the AWS SDK needs Tokio; GPUI has its own executor.

## R5 · The set together

`cargo generate-lockfile` with Cargo 1.97 finds versions for all crates named in `docs/ARCHITECTURE.md` together. Nothing was compiled.
