# Contract: packages

## Files of a release `v<version>`

| File | Holds |
|---|---|
| `paguri-<version>-macos-aarch64.zip`, `…-macos-x86_64.zip` | `Paguri.app` |
| `paguri-<version>-linux-x86_64.tar.gz` | `paguri.app/` with `bin/paguri`, `share/applications/dev.shoal.Paguri.desktop`, the icon, `LICENSE`, `README.md` |
| `paguri-<version>-windows-x86_64-setup.exe` | The installer |
| `SHA256SUMS.txt` | One line for each file above |
| `SHA256SUMS.txt.minisig` | Signature with `assets/release/paguri.pub`; signed comment `paguri v<version>` |

## `install.sh`

| | |
|---|---|
| `PAGURI_CHANNEL` | `stable` (default) or `preview`; anything else is refused |
| `PAGURI_BUNDLE` | A file instead of a download, with `SHA256SUMS.txt` beside it |
| Linux | `~/.local/paguri.app`, `~/.local/bin/paguri`, `~/.local/share/applications/dev.shoal.Paguri.desktop` |
| macOS | `/Applications/Paguri.app`, `~/.local/bin/paguri` |
| Refuses | another system, a wrong checksum, a program that says another version, a `~/.local/bin/paguri` that is no link. What was installed then stays |

## Installer for Windows

`%LOCALAPPDATA%\Programs\Paguri\paguri.exe`, an entry in the start menu, and one in the list of apps. Refuses while the program is in use. The uninstaller asks whether to run `paguri erase --yes`; without an answer (`/VERYSILENT /SUPPRESSMSGBOXES`) it does not.
