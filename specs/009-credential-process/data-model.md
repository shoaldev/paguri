# Data model: credential_process

Adds to [002](../002-aws-files/data-model.md) and [008](../008-tray-background/data-model.md).

## Method. New, in `workspace.json`

`Workspace.method`

| Value | Means |
|---|---|
| `credential-file-method` | keys in the credentials file. The default; also when the field is missing, and then not written |
| `credential-process-method` | an entry in the config file that asks Paguri |

The version number stays 1, as when 012 added addresses. An older development build does not open a file that has the field.

## OwnedEntry. New field

| Field | |
|---|---|
| `OwnedEntry.config` | the entry is in the config file, where a section is named `profile name`. Missing means no |

`lines` holds the hashes of what was written, as before: with an existing section only our settings, not its header, and not a region that the person had already. In both sections of `default` the lines are the same but for their indentation.

## Entry. New, only in memory

What a start hands to the editor of the files, in place of keys alone.

| | Goes to |
|---|---|
| Keys | the credentials file |
| Command line: the program, quoted, `session generate` and the number of the session | the config file |

## Foreign settings of the config file

| Setting | Keys | Command line |
|---|---|---|
| `role_arn`, `web_identity_token_file`, `sso_*` | yes | yes |
| `credential_process` that is not ours, `aws_access_key_id`, `aws_secret_access_key`, `aws_session_token`, `login_session` | no | yes |
| `region`, another than that of the session | no | yes |

## Active session. Changed

Holds its keys, with both methods, until it stops. With the command line a renewal writes no file.

## Answer to a question for keys

| Session | Answer |
|---|---|
| active, keys valid | the keys |
| active, keys ended, the last try failed | why, at once. In the minute after waking the network may need a moment: as the line below |
| active, keys ended, else | waits for the renewal: the keys, or why. After 20 seconds: no answer |
| starting or inactive | not active |
| no such number | not there |
| stops while the question waits | not active |

## Keys for a tool

`Version` 1, `AccessKeyId`, `SecretAccessKey`, `SessionToken`, `Expiration` in UTC with whole seconds, rounded down: `2026-12-24T15:40:00Z`.

## Files beside `workspace.json`. New

| File | |
|---|---|
| `instance.pid` | Windows only: the number of the process that runs, written before it listens |
