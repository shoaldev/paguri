# Contract: the config file

Adds to [002](../../002-aws-files/contracts/aws-files.md), which holds for this file too: which file, copies, the lock, what is not written, what goes after a kill. Only for `credential-process-method`.

## What is written

```ini
[profile shop-prod]
credential_process = "/Applications/My Apps/Paguri.app/Contents/MacOS/paguri" session generate 12
region = ap-southeast-1
```

- `[default]` for `default`. A new section goes to the end.
- If the profile has a section, the lines go right below its header, with the indentation of its first setting. Nothing else moves.
- `[default]` and `[profile default]` both there: into both.
- `region` is left out where a section of the profile has the same one.
- Quotes only when the path needs them (research R3).
- A renewal writes nothing.
- The credentials file has no entry. One of ours that was left there goes first.
- Another session with the same profile: its lines are replaced in one write.

## When it asks

| Under the name of the profile | |
|---|---|
| Credentials file: anything that is not ours | asks; on agreement the entry goes |
| Config file: a foreign setting of `data-model.md` | asks; on agreement only those lines go, with the indented lines that belong to them |
| Config file: anything else | no question |

A line of ours that somebody changed is foreign.

## What is taken out

Our lines, when the session stops, the app quits, the method changes, or at the next start after a kill. The section goes only if Paguri made it and nothing else is in it. Without a question before, the file is then as it was, byte for byte.
