# Contract: the AWS files

## Which files

`AWS_SHARED_CREDENTIALS_FILE` and `AWS_CONFIG_FILE` when set and not empty, a leading `~/` being the home folder;
otherwise `.aws/credentials` and `.aws/config` in the home folder. A symbolic link is followed and stays.

## What is written

In the credentials file, with the line ending that the first line of the file has (`\n` for a new file):

```ini
[shop-prod]
aws_access_key_id = ASIA…
aws_secret_access_key = …
aws_session_token = …
region = ap-southeast-1
```

- A new entry goes to the end. If the last line has no line break, it gets one first.
- A replaced entry keeps its place.
- A renewal changes the three key lines where they are.
- The file is replaced as a whole, mode 0600 on macOS and Linux. A missing folder is made with mode 0700.
- Paguri adds nothing to the config file, except with `credential-process-method` ([009](../../009-credential-process/contracts/aws-files.md)).

## When it asks

| What is there under the name of the profile | |
|---|---|
| Credentials file: nothing, or exactly the lines of an OwnedEntry | no question |
| Credentials file: anything else, also our entry after a change, and `[ name ]` | asks |
| Config file, `[profile name]` (and `[default]` for `default`): `role_arn`, `web_identity_token_file` or `sso_*` | asks |
| Config file: only other settings | no question |

The question names each file and the path of its copy, and carries a hash of what was found. The answer brings
the hash back: if the file changed in between, Paguri asks again. Nothing is written and no keys are asked for
before the answer. The check is made again just before writing.

On agreement, for each file with something foreign:

1. A copy is made beside the path the person knows (not beside the target of a link), readable only by the
   user: `credentials.before-paguri`. If it exists, `credentials.2.before-paguri`, then `3`.
2. Credentials file: the entry is replaced, from its header to its last setting. If it is there twice, all are
   replaced by one. Comments and blank lines after the last setting stay.
3. Config file: only the lines that made Paguri ask go, with the indented lines that belong to them.

If a copy fails, nothing is written.

## What is taken out when a session stops

- The lines of the OwnedEntry, if they are all there: the file is as before, byte for byte. The line break that
  was added goes too if the entry was last. A file that Paguri made and that is now empty is deleted.
- If somebody changed the entry: only the lines whose hash is known. The header stays as long as another line
  is left under it. An indented line that belongs to one of ours goes with it.
- If somebody replaced the key lines or put an indented line under one, a renewal writes nothing and the session stops.

## What is not written

A file that is not UTF-8, begins with a BOM, has a carriage return without a line feed, text before the first
section, a header without `]`, or a line that is no setting, comment, blank or indented. A file that is
read-only or cannot be read. The error names the file and the number of the line, **never its text**.

## After a kill

At the next start, before anything else: `.paguri-*.tmp` files in the folders of the AWS files are deleted, and
every OwnedEntry is taken out as above. An entry whose file cannot be written now keeps its record, and the app
reports it.
