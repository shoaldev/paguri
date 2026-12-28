# Security

For people who decide whether Paguri may be used at work. **Paguri is an alpha. Its code was reviewed by the
project itself, with an AI agent, not yet by anybody outside.** What was found is in
[research R7](specs/011-release/research.md#r7-security-review).

## Report a problem

Privately, with **Report a vulnerability** on the [Security tab](https://github.com/shoaldev/paguri/security)
of this repository. Please open no public issue. Leave keys, tokens and account numbers out. Fixes come in a new
version; only the newest one is maintained.

## What is stored, and where

| What | Where |
|---|---|
| Tokens of AWS Single Sign-On; long-term keys of an IAM User; keys got with an MFA code | The keychain of the system: macOS Keychain, Windows Credential Manager, or the Secret Service on Linux. Without one they are not kept |
| Short-lived keys of an active session | Memory, and by default the AWS credentials file, from which they go when the session stops. With `credential-process-method` (Options) never on disk: AWS tools ask Paguri for them |
| The login on the page of a company (SAML) | A browser profile of its own, kept by Chrome, Edge, Brave or Chromium. Paguri never reads the password or the cookies |
| Names of sessions, account numbers, roles, regions, start addresses, settings | `workspace.json` and `window.json`, without secrets |

The files of Paguri are in `~/Library/Application Support/Paguri` (macOS), `%LOCALAPPDATA%\Paguri` (Windows) and
`~/.config/paguri` (Linux). In your AWS files Paguri changes only its own entries; it replaces one of yours only
after you agreed, and keeps a copy named `*.before-paguri`. No log is written.

## Who Paguri talks to

Nobody but AWS, the page where you log in, and GitHub. There is no telemetry.

| Where | Requests |
|---|---|
| AWS Single Sign-On (`oidc.*`, `portal.sso.*`) | `RegisterClient` with the client name `Paguri`, `StartDeviceAuthorization`, `CreateToken`, `ListAccounts`, `ListAccountRoles`, `GetRoleCredentials`, `Logout` |
| AWS STS (`sts.*`) | `AssumeRole`, `AssumeRoleWithSAML`, `GetSessionToken` |
| `signin.aws.amazon.com/federation` | `getSigninToken` with the issuer `Paguri`, when you open the web console |
| `api.github.com` | The list of releases, once a day, with nothing about you |
| `github.com`, and where it keeps its files (`*.githubusercontent.com`) | macOS and Linux: a newer version, its checksums and their signature |

Options › General › Updates turns off what goes to GitHub.

Every request names `Paguri` in its user agent; in CloudTrail look for `app/Paguri` in `userAgent`. The role
session of an IAM Role Chained is named `paguri-` and your user on the computer, unless you set another name.

## Who can get the keys

- **Programs that run as you** can: they can read the credentials file, or ask Paguri as the AWS CLI does.
  Paguri does not protect you from them.
- **Other users of the computer** cannot. Files and the socket are open to you only. On Windows each answer also
  carries a random number that only you can read, so that no other program can answer in place of Paguri.

## Known limits of the alpha

- **Windows** does not know who made the installer and SmartScreen warns. On macOS the app is signed with a
  certificate of our own, that of Coris, and is not notarized. Check a download as below.
- **Linux**: when you open the web console, its address is for a moment visible to other users of the same
  computer, in the list of processes. It lets somebody in for 15 minutes. On a computer that you share, use Copy instead.
- **Linux**: another program that may send messages to Paguri over D-Bus can cut it off from there
  ([RUSTSEC-2026-0724](https://rustsec.org/advisories/RUSTSEC-2026-0724)). The tray, the keychain or notifications can
  then stop working until you start Paguri again. The libraries that Paguri uses do not have the fix yet.
- **Windows in a domain**: entries of the Credential Manager can follow you to other computers, if your company
  has set that up.
- A copied console address stays in the clipboard, and in its history if you have one.

## Check a download

The install script compares the checksum. To check who made it, with [minisign](https://jedisct1.github.io/minisign/)
and the key in [`assets/release/paguri.pub`](assets/release/paguri.pub):

```sh
minisign -V -p paguri.pub -m SHA256SUMS.txt
shasum -a 256 -c --ignore-missing SHA256SUMS.txt
```

Every release is built by [a workflow](.github/workflows/release.yml) from a tag of this repository.
Dependencies are checked for known holes by CI.

## Updates

On macOS and Linux Paguri installs new versions by itself, if it may write to the folder of its app. On Windows it only
tells. **To decide yourself**, turn off "Install updates automatically" in Options › General › Updates: then it
asks nobody until you press Check now, and installs only when you choose Restart to update.

Before anything of a download runs, Paguri checks the signature of the checksums with the key that is built into it,
that they were signed for this version, and the checksum of the file. A version that is not signed is thrown away and not
tried again. The new version is put in place when you quit or restart Paguri, after every session has stopped. If it
does not start after a restart, the one before it comes back.

Whoever has the signing key could hand a program to every Paguri. It is a secret of the release workflow and is used
for nothing else, not for Coris either.

## Remove Paguri

1. Log out of your integrations in the window. That also ends the login at AWS; without it, it lasts until it ends by itself.
2. Quit Paguri in the menu of its tray icon.
3. macOS and Linux: `paguri erase --yes` removes the entries in the keychain and in your AWS files, the browser
   profiles and the settings. Windows: the uninstaller asks for it.
4. macOS: delete `/Applications/Paguri.app` and `~/.local/bin/paguri`. Linux: `~/.local/paguri.app`,
   `~/.local/bin/paguri` and `~/.local/share/applications/dev.shoal.Paguri.desktop`.

The copies `*.before-paguri` beside your AWS files stay; they are yours and may hold your own keys.
