# Research: Automatic updates

On 2026-12-28, from `../coris` (spec 045 and `coris_workspace::updates`) and the code of 011.

## R1. Download

**Decision**: `paguri_aws` gets the files with the connector it has (011, R6), follows at most five redirects itself, `https` only, and writes to a file piece by piece, with a limit for the size. The address is made from the version; none is taken from the answer of GitHub.

**Instead**: `curl`, as Coris: Paguri already has a client that knows the proxy.

## R2. Checking

**Decision**: `minisign-verify` 0.3 (no dependencies, as Coris) and `sha2`, which is here. The key is `assets/release/paguri.pub`, in the program. The list is checked before the big file is fetched.

The signature of the published `v0.1.0-alpha.1` is a test, so the key and the format are those of real releases.

## R3. Putting it in place

**Decision**: as Coris, a helper: a copy of the running program in `update/`, started with a pipe that ends when Paguri has ended. It renames the old app away and the new one in. The new version is unpacked beside the old one, so that both renames stay on one disk; `ditto` and `tar` unpack, as `install.sh` does. No new library for that.

**Simpler than Coris**: the new program says its version before it is put in place, on both systems and in both cases, so the file `Info.plist` need not be read, and nothing is run afterwards at Quit. No lock for the moment between the renames. No kept download.

## R4. Quit or shut down

**Decision**: `Command::Quit` from the person's Quit puts a ready version in place after the sessions have stopped; `Command::ShutDown`, sent when the system ends the app, does not. The Dock of macOS cannot be told apart from a logout.

## R5. macOS

**App Management** (macOS 13) may refuse the rename. Coris tried it with the same certificate (`specs/045-auto-update/spike`): allowed for an app that replaces itself with one of the same identity. When refused, the person is told what to allow, and the version is not marked as failed.

**Keychain**: the identity stays the same (011, R2), so it does not ask again.

## R6. Windows

**Decision**: only told. The program cannot be renamed safely while a tool runs it for keys, the installer has no trusted signature, and Coris has nothing to follow there.
