# Data model: AWS Single Sign-On from the command line

Adds to [002](../002-aws-files/data-model.md).

## Integration (`workspace.json`)

| Field | Kind | Rules |
|---|---|---|
| `id` | number, never used again | given by the workspace, from the same counter as sessions |
| `alias` | text | not empty |
| `start_url` | text | begins with `https://`, has a host, no spaces; what follows `#` and a last `/` are cut off |
| `region` | text | as for a session |

Signed in or not is not saved: the keychain knows, and a request answers "not signed in". 005 shows it.

## Session

The kind Single Sign-On now has `integration` (one of the workspace's), `account_id` (12 digits) and `role`
(not empty, no control characters).

## Sign-in (keychain only)

`start_url`, `client_id`, `client_secret`, `access_token`, `refresh_token` or none, `ends_at`. The registration is
part of it, since extending needs both. A value that is not understood counts as not signed in.

## Account role

`account_id`, `account_name`, `role`. Sorted by account name, number and role. Not saved; 005 makes sessions of them.

## Kinds of failure (FR-009)

| Kind | When | Tried again while renewing |
|---|---|---|
| not signed in | no sign-in, it ended, nobody answered in time | no |
| access denied | denied in the browser; the role is not given to the person | no |
| no network | no connection, no answer | yes |
| slowed down | AWS asks for it, or has a failure of its own (5xx) | yes |
| wrong input | no portal, wrong region, wrong clock, a value that cannot be | no |
| keychain unavailable | none, or locked | yes |
| AWS file not writable | also not readable, in use, or not understood | yes, as in 002 |
| unexpected | anything else | no |
