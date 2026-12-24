# Research: credential_process

Done on 2026-12-24. "Measured" means `aws` 2.44.7, the Go SDK (`config` 1.34.3, which Terraform builds on) and the JavaScript SDK (`credential-providers` 3.1197.0) on macOS, with made-up keys and files in a
temporary folder. What is said about **Windows is only read**, not tried; the same goes for the other SDKs.

## R1 · What AWS tools make of the entry

| Case, `credential_process` in `[profile p]` of the config file | CLI | Go | JavaScript |
|---|---|---|---|
| alone, with `region` beside it | asks | asks | asks |
| keys under `[p]` in the credentials file | those keys | those keys | those keys |
| only a region under `[p]` in the credentials file | asks; **that region** | asks; **that region** | asks |
| keys in the same section of the config file | asks | **those keys** | **those keys** |
| `role_arn`, or a complete `sso_*` set | not asked, an error | – | – |
| `sso_start_url` alone | – | refuses the profile | asks |
| `login_session` | an error, not asked | an error, not asked | asks |
| a path with spaces, in double or single quotes | runs | runs | runs |
| ` #` in the path | runs | cuts the line there | fails |
| the same section, or the same key, twice | **the whole file is refused** | – | – |
| an indented line after it | belongs to its value | – | – |
| `[default]` and `[profile default]` | the last of the two counts | `[profile default]` | `[profile default]` |
| the command fails | shows its error output | shows it | "Could not load credentials" only |
| the command is not there | "No such file", with the path | the same | "Could not load credentials" only |

## R2 · What is written

- **Decision**: two lines, `credential_process` and `region`, in the config file.
  - No section for the profile: a new one at the end.
  - There is one: the lines go below its header, and the rest stays where it is. A second section would make the CLI refuse the file.
  - `[default]` and `[profile default]` both there: into both, because tools do not agree on which counts.
  - The person has the same region: only our first line is written. Their line stays theirs.
- The new lines get the indentation of the first setting of the section, so that the person's own lines do not become part of our value.
- **Foreign**, so the app asks: what 002 asks about, and also a `credential_process` that is not ours, keys, `login_session`, and another region. On agreement a copy is kept and only those lines go.
  In the credentials file: anything under the name of the profile, as in 002. It goes as a whole, because tools prefer its keys and its region.
- **Region**: decided by the person on 2026-12-24. **Why**: with the region of the file, tools would work in another region than Paguri shows.
  **Alternative**: write the region to the credentials file, which wins; but story 1 says that file has no entry.
- **Owned lines** are remembered by hash, as in 002, so they are taken out by the same rules and also after a kill.

## R3 · The path

- **Decision**: the program of the app, `current_exe` read once when it starts. On Linux it would later say "(deleted)" after an update.
- An entry lives only as long as the app. So it is right after every start, also after an update or a move in between. The person decided on 2026-12-24 that nothing is installed.
- The app is moved while a session is active: tools say "No such file" with the old path. The next start of a session says it too (story 3); quitting and opening the app mends it.
- Which folder is asked follows from the program: a development build has its own (004), so its entries reach it and not an installed copy.
- **Quotes**: double quotes, as the documentation of AWS says, when the path has anything but letters, digits and ordinary signs. Refused, with a message: a path that is not UTF-8, has a control character, `"`, `#` or `;`;
  on macOS and Linux also `$`, a backtick and `\`; on Windows also `%`.
- **Windows**: Go and others run `cmd.exe /C`, which drops the outer quotes when one of `&<>()@^|` is between them, and takes a path apart at `,` and `=`. A path with any of them is refused as well, with or without spaces: `C:\Program Files (x86)` is one. 011 must not install there.
- **For 011**: an AppImage runs from a folder that changes; it has to give its own path. A Windows program without a console can still write into the pipe a tool gives it.

## R4 · One program

- **Decision**: the program of the app answers, as `docs/ARCHITECTURE.md` says, before any code of the window.
- **Measured** with a throw-away program that has the whole interface linked in, release build, 36 MB, asking over a Unix socket: 3.8 ms, 4.5 at most; 50 at once 51 ms. The very first run after a build took 0.5 seconds, for the check of macOS.
- **Alternative**: a small second program: about 2 ms less, and one more file to sign and to find.

## R5 · Who may ask

| | macOS, Linux | Windows |
|---|---|---|
| Others cannot connect | the folder is 0700, the socket 0600 | the pipe lets others only read, by default; asking needs writing |
| Checked for each question | the user of the other side (`peer_creds`) is the owner of the socket; also refuses `root` | – |
| Nobody poses as Paguri | the folder is the user's | a pipe can be made by anyone who is first: the command compares the process behind it with `instance.pid` in the user's folder |

- `instance::claim` makes the folder without a mode today, so on a new computer it is 0755. **Decision**: it uses `make_folder` of `paguri_core`.
- The option `mode` of `interprocess` is not supported on macOS, so the mode is set after the socket is made, as now. The check of the user closes that moment.
- A program of the same user can ask, just as it can read the credentials file. Constitution III asks for no more. No keys are on disk, which is the point.
- `sudo terraform` gets nothing: `root` is another user, with another home folder.
- **For the review of 011**: the pipe of Windows, and whether a process number can be faked there.

## R6 · When keys are given

- The service keeps the keys of active sessions in memory, with both methods, and answers from there. Asking never causes a request to AWS while the keys are valid (FR-006 allows it only for the last ten minutes).
- It renews by the clock, 10 minutes before the end (002). The command gives what there is, with its real end.
- The CLI asks again from 15 minutes before the end, and insists from 10. So for about five minutes in each hour a program with many requests runs the command often; 4 ms each.
  **Alternative**: renew earlier. More logins in the background for companies (012), for little.
- **The keys have ended**, after a sleep or without a network:
  - the last try found no network, or failed otherwise: a sentence, at once
  - else the question looks at the clock, as the service does every 10 seconds, and waits for the renewal, 20 seconds at most. **Why**: a tool that runs on after waking gets keys instead of an error (story 1, scenario 2).
- Answered for any active session, whatever the method: the command says what FR-001 says, and the file has the same keys.

## R7 · Changing the method

- **Decision**: with sessions that run or start, a question that lists them, as logging out of an address does (012); then they stop, and the method changes. Without any, it changes at once. They are not started again: the spec says stop.
- Each owned entry knows its file, so one that could not be removed is still taken out later, whatever the method is then. Before an entry in the config file is written, one of ours in the credentials file has to be gone: tools would prefer it.

## R8 · What the tests can reach

- The files, the quoting, the service with paused time, the socket with a second process, the program without an app, and the window.
- Not another user of the computer, nor Windows beyond what CI runs: by hand.
- Real tools: `aws configure export-credentials` needs no network, so the quickstart uses it.
