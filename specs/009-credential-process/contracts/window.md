# Contract: Options and messages

Sizes and labels: `../shoal-design` at `d9727a1`, `Options.html` card 1. Card 2, "The paguri command is missing", is **not built** (spec, Clarifications); the design has to follow. Adds to [006](../../006-named-profiles/contracts/window.md).

## Options, General

"Method" becomes a list:

| Choice | In the list | Below the field once chosen |
|---|---|---|
| credential-file-method | Short-lived keys in ~/.aws/credentials, renewed while the session is active. Default. | Works with every tool that reads the AWS files. |
| credential-process-method | No keys on disk: tools ask Paguri each time. Some older tools and containers cannot. | No keys on disk: tools ask Paguri each time. Some older tools and containers cannot. |

- No session runs or starts: applies at once.
- Else a question: "Change the method?", "These sessions stop:" with alias and role of each. Buttons Cancel, Change; the focus is on Cancel. After Cancel the field shows the old method.

## The Replace question, with credential-process-method

| In | Text |
|---|---|
| credentials file | Tools read this profile in `~/.aws/credentials` first. Starting this session takes it out. |
| config file | You already have this profile in `~/.aws/config`. Starting this session takes its settings for keys, role, login and region out; the rest stays. |

Copies as in 006. With `credential-file-method` the texts of 006 stay.

## Messages

| When | | Title | Text |
|---|---|---|---|
| a start, the program is gone | error | Shop Production: did not start | Paguri was moved or removed. Quit it and open it again. |
| a start, its path cannot be used | error | the same | AWS tools cannot read the path of Paguri. Move it to a folder with letters, digits and spaces only. |

The title has the form of every failed start: alias, colon, what happened.
