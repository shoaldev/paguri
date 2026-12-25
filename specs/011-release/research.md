# Research: First release

On 2026-12-25, from the workflows and scripts of `../coris`, the sources of the crates in `Cargo.lock`, and the pages linked here.

## R1. How a release is made

**Decision**: as Coris. A tag `v*` starts `release.yml`: the tag is compared with `Cargo.toml`; macOS (both processors), Linux and Windows are built, packaged and installed once; checksums are made and signed; a draft is written, downloaded again and checked by `scripts/verify-release.sh`; when CI has passed on the same commit, it is published. `scripts/release.sh` makes the version, the changelog and the tag. A failure leaves a draft that nobody sees.

**Different from Coris**: Windows; `gh` makes the draft instead of an action of somebody else, since that job may write releases; actions that are not GitHub's are pinned by commit; no updater.

## R2. Signatures

**Decision** (spec, 2026-12-25): on macOS a certificate of our own (`MACOS_SIGNING_P12`), on every system `SHA256SUMS.txt` with a minisign signature whose signed comment names the version. The key for checking is `assets/release/paguri.pub`; with the placeholder `UNSET` in it no release can be made.

**Shared with Coris** (2026-12-25): the macOS certificate, so its name is that of Coris; macOS tells the two apps apart by their identity. Not the minisign key: Coris trusts its key for updates it installs by itself, so a leak here must not reach it.

**Why a certificate of our own**: with an ad hoc signature every version is another program to the macOS keychain, which would ask again after each update. A download by `curl` has no quarantine mark, so Gatekeeper does not stop it; the zip taken with a browser does get it.

## R3. Windows

**Decision**: an installer by Inno Setup for one person, without an administrator, always in `%LOCALAPPDATA%\Programs\Paguri`.

**Why**: 009 (R3) needs a path without brackets and one that stays. It refuses while Paguri runs: closing the window only hides it, so the usual way to close programs does nothing. The C runtime is in the program. The uninstaller asks whether to erase everything (R5). Inno Setup is not on the runner; it is taken from its release with a fixed hash.

**Instead**: MSIX (needs a certificate that the system trusts), WiX (more for the same).

## R4. macOS and Linux

**Decision**: `Paguri.app` in a zip, and `paguri.app/` in a tar.gz, both installed by `assets/site/install.sh`, which checks the checksum and the version, keeps the old copy until the new one is in place, and never needs root. The script is on GitHub Pages and is deployed after a release.

**Why no AppImage**: it runs from a folder that changes, which `credential_process` cannot name (009, R5). `LSAppNapIsDisabled` is in `Info.plist` because of 008.

## R5. Removing it

**Decision**: `paguri erase --yes` takes out the entries in the AWS files and everything in the keychain, then the folder. It refuses while Paguri runs, and without `--yes` only says what it would do. The first failure ends it with the list still there, so that it can be tried again.

**What stays**: the copies `*.before-paguri` (they are the person's), and logins that AWS Single Sign-On still knows until they end: Log out in the window ends them there.

## R6. New versions

**Decision**: `GET api.github.com/repos/shoaldev/paguri/releases` at the start and once a day, an hour after a failure, with no more than `User-Agent: Paguri`. The window or a notification says it once for each version, also after a restart. Options turns it off. Nothing is downloaded. A stable version is told only of stable ones. A development build asks nobody.

**How**: with the connector of the AWS SDK, as the web console (010, R4), so proxies work and there is no second HTTP library. `semver` compares; it was compiled already.

## R7. Security review

An AI agent that had not written the code read `main` at `d845b12` on 2026-12-25; it ran nothing and tried nothing on Windows or Linux. This is the review of the project itself, not of someone outside. **Nothing of high severity.**

| # | Severity | Finding | What was done |
|---|---|---|---|
| 1 | medium, Windows | After a crash another user of the computer could take the name of the pipe, get the process number of the dead Paguri, and hand out keys of their own account | fixed: every answer begins with a random number from a file that only the user can read |
| 2 | medium, Linux | GPUI opens the browser with the address of the web console as an argument, which other users of the computer can see; it is good for 15 minutes | **open**, in `SECURITY.md`. A page in a file cannot be read by the browsers from Snap, the default on Ubuntu. To decide before the stable version |
| 3 | low | The copy of the credentials file held keys of sessions that were active | fixed: our entries are not copied |
| 4 | low, Windows | A second start believed any answer to "show your window" | fixed with 1. What is left: a service with the right to impersonate could pose as the user who connects |
| 5 | low, Windows | `reg` and `taskkill` were looked for beside Paguri first | fixed: full paths |
| 6 | low, Windows | Data and keychain entries could follow a person to other computers of a domain | fixed for the data: `%LOCALAPPDATA%`. The keychain library cannot be told; in `SECURITY.md` |

**Dependencies**: `cargo deny` runs in CI: no known hole, only crates.io, licenses from a list (`deny.toml`). Unmaintained crates that come with GPUI are not reported.

**Not done**: the packages do not carry the license texts of all libraries. To do before the stable version.

## R8. Logo and name

**AWS**: the [guidelines](https://aws.amazon.com/trademark-guidelines/) allow the name in plain text to say what a program works with, and no logo without a written permission. The window now says "AWS" in text; the drawing is gone from the program, not from the history of this repository.

**Paguri**: no program of this name was found on the web, on crates.io or on npm, only small repositories. This is no legal check.

**Identity**: `dev.shoal.Paguri`, as Coris; before it was `dev.coris.paguri`. Development builds keep their keychain entries.

## R9. What becomes public with the repository

Every commit was searched for keys, account numbers and addresses: only invented ones. The commits hold the name and email address of their author.
