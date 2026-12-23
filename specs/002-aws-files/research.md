# Research: Sessions and safe AWS files

Done on 2026-12-23. "Measured" means `aws` 2.43.1 on macOS with made-up keys, files in a temporary folder and an
endpoint on the computer itself.

## R1 · What AWS tools make of the files

The [documentation](https://docs.aws.amazon.com/sdkref/latest/guide/file-format.html) leaves much open, so it
was measured.

| Case | What the CLI does |
|---|---|
| `region` in the credentials file | uses it, even before the one in the config file. The documentation names only the three keys for this file; the design and FR-007 write `region`, and it works |
| Static keys or `credential_process` in the config file | the credentials file wins |
| `role_arn` or `web_identity_token_file` in the config file | **the config file wins**; our keys are not used |
| `sso_account_id`, or a complete `sso_*` set, in the config file | **the config file wins**. `sso_session` or `sso_start_url` alone does not |
| `source_profile`, `mfa_serial`, `external_id` without `role_arn` | no effect |
| `[profile default]` and `[default]` together | either can hold the setting; both have to be looked at |
| `[profile "p"]`, `[profile   p]`, `ROLE_ARN` | the same as `[profile p]` and `role_arn` |
| `[ p ]` in the credentials file | not the profile `p` |
| A section or a key twice, text before the first section, a line without `=`, `[p` without `]`, a BOM, bytes that are not UTF-8 | the whole file is refused |
| An indented line | belongs to the value above |
| `#` and `;` comments, a comment after `[p]`, `:` for `=`, CRLF | fine |
| `/ @ + : .` in a name | fine |

## R2 · Which entries of the config file matter

- **Decision** (by the user, 2026-12-23): an entry in the config file counts as foreign only when it has
  `role_arn`, `web_identity_token_file` or a setting that begins with `sso_`. On agreement only those lines go;
  `region`, `output` and the rest stay.
- **Why**: only those make tools pass over our keys (R1). Asking about each `[default]` with a region would ask
  nearly everyone, and replacing it would lose settings for nothing.
- **Alternatives**: ask about every entry with the name, as the spec said at first; refuse to start until the
  person edits the file.
- The spec is changed to say so.

## R3 · An editor of our own

- **Decision**: work on lines of bytes; keep each line as it is and only add or take out whole lines.
- **Why**: a library that reads and writes INI loses comments, order and line endings (`docs/ARCHITECTURE.md`).
- What the CLI refuses, Paguri does not write either, except for a section that is there twice: it is
  understood, and the spec asks for it.

## R4 · Replacing a file

- **Decision**: `tempfile` 3 instead of `atomic-write-file`: a file `.paguri-*.tmp` in the folder of the target,
  written, synced and moved over it.
- **Why**, from the source of both:
  - `tempfile` makes the file with mode 0600. `atomic-write-file` uses 0666 or the mode of the old file.
  - Both leave their file behind when the app is killed, **with keys in it**. With `tempfile` we choose the
    name, so the next start can find and remove it. The other uses `.credentials.` and six letters, which
    may be anybody's.
  - Tests need `tempfile` anyway.
- Both replace a symbolic link by a file, so the path is resolved first.
- A move would also replace a file that is marked read-only; that is checked before.
- Windows has no mode: the file gets the rights of the user's folder. A move fails there while another program
  has the file open; it is tried again for up to 2 seconds.

## R5 · The lock

- **Decision**: `File::try_lock` of the standard library on `aws-files.lock` beside `workspace.json`, tried for up
  to 5 seconds. `fs4` is not needed.
- **Why**: tried on 1.100.1: a second handle gets `WouldBlock`. The AWS file itself cannot carry the lock,
  because replacing it makes a new file. A lock file in `~/.aws` would be litter in the user's folder.
- For programs that do not know the lock, the file is read again just before the move; if it changed, the edit
  is made again on the new content, up to 5 times.

## R6 · Knowing our own entry

- **Decision**: `workspace.json` keeps a SHA-256 hash of each line that was written (`sha2`).
- **Why**: "changed since" needs the content, and the content is secret. The standard library's hash may
  change between Rust versions.
- **Alternatives**: a comment in the AWS file that marks the entry: it says who wrote it, not whether it was
  changed, and it is one more line in the user's file.

## R7 · Time

- **Decision**: every 10 seconds, compare the system clock with the time to renew.
- **Why**: timers stand still while a computer sleeps, on macOS and Linux. A short check sees the jump within 10
  seconds of waking, without a library for each system; 008 asks for one minute.
- Renew 10 minutes before the end, and never sooner than 1 minute after the last keys: a source may give keys
  that end soon, and that must not become a loop.
- Pauses after a network failure: 5 seconds, doubled each time, 5 minutes at most.

## R8 · Generated files

- **Decision**: `proptest` for SC-001.
- **Why**: it makes a failing file small enough to read. Written by hand, the generator would be ours but
  not the shrinking.

## R9 · What Leapp does

Its documentation says that a new profile puts a session in stop mode, that a deleted profile's sessions go to
`default`, and that keys are renewed every 20 minutes. It says nothing about two sessions with one profile, a
crash, or a copy of the file. Our 10 minutes before the end are the spec's choice: fewer requests, same effect.
