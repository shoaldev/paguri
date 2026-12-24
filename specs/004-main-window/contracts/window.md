# Contract: the main window

Sizes, colors and labels: `../paguri-design` at `5d8fe10`, `screens/Main.html`. What is not listed here is as drawn there.

## Program

`paguri_ui` has one entry: run, with the started service or the error that kept it from starting, and the folder for
`window.json`. It returns when the app ends; the sessions are stopped by then.

## From the person to the service

| Action | Command |
|---|---|
| Start Session | Start, without an agreement |
| Stop Session | Stop |
| Pin Session, Unpin Session | Change session, with the pin turned |
| Delete Session, after a question | Delete session |

| Way | Start and stop | Pin | Delete |
|---|---|---|---|
| Double-click on the row | yes | | |
| Icon of the row; a double-click counts once | yes | | |
| Right-click menu | yes | yes | yes |
| Bar at the bottom | yes | yes | yes |
| `Enter` on the row | yes | | |

The bar is there while a session is selected. The menu has no more entries than these until 005–010 add theirs.

## Keys

| Key | Where | Does |
|---|---|---|
| Tab, Shift Tab | window | next, previous part: top bar, sidebar, table, column names, bar, messages |
| Up, Down, Page Up, Page Down, Home, End | table | select |
| Enter | table | start or stop |
| Menu key, Shift F10 | table | the menu of the selected row |
| Escape | table | nothing selected |
| Ctrl F, ⌘F | window | to the search |
| Escape | search | clears it |
| Enter, Down | search | to the first row |
| Enter, Space | a button or a line of the sidebar | presses it |
| ⌘Q, on Linux and Windows Ctrl Q | window | quits; the sessions stop |

The part with the focus has a blue ring when it was reached by keyboard. After a menu or a question the focus goes back.

## Without rows

| When | Text | Button |
|---|---|---|
| no sessions | as in `States.html`, card 1 | Add Integration, Add Session |
| nothing found | No sessions match “…” | Clear search |
| nothing pinned | No pinned sessions. Pin one from its menu. | |

## Messages

Bottom right. The title begins with the alias of the session, if there is one, else with a capital letter. Errors stay until closed; warnings leave
after 5 seconds. *Renewing* means that the session was active in the last snapshot.

| Failure | | Title | What to do |
|---|---|---|---|
| not signed in | warning | login ended | Log in to the integration again, then start the session. |
| access denied | error | access denied | AWS refused the role. It may have been removed; sync to update the list. |
| no network, starting | error | no connection to AWS | Check the network and the proxy, then start the session again. |
| no network, renewing | warning | no connection to AWS | The session works until its keys end. Paguri keeps trying. |
| slowed down, starting | error | AWS is busy | Start the session again in a moment. |
| slowed down, renewing | warning | AWS is busy | The session works until its keys end. Paguri keeps trying. |
| keychain unavailable | error | system vault is locked | Unlock the keychain to use your sessions. |
| keys ended | error | stopped | Its keys ended and there were no new ones. Start it again. |
| entry changed by somebody else | error | stopped | Another program changed the profile. Start the session again. |
| file not readable, writable, in use, not understood | error | cannot use the file | the sentence of the error, which names the file and the line |
| wrong input, newer workspace, unexpected | error | something went wrong | the sentence of the error |
| the profile is in the AWS files already (R7) | error | the profile … is in use | It is in … and Paguri did not write it. Rename it there, or give the session another profile. |

No message holds a key, a token or a line of a file: the errors have none.
