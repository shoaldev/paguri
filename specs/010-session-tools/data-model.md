# Data model: Session tools

## Kept

| Field | In | |
|---|---|---|
| `Workspace.console_hours` | `workspace.json` | 1 to 12. 1 when missing, and then not written |
| `Workspace.segments` | `workspace.json` | in the order they were saved; not written when empty |
| `Layout.hidden` | `window.json` | columns; never Session |
| `Layout.segments` | `window.json` | whether they are unfolded; yes when missing |

## Segment

`name`: trimmed, not empty, one line, once. `filter`: not empty.

## Filter

| Kind | Values | A session fits |
|---|---|---|
| `providers` | single-sign-on, federated, iam-role-chained, iam-user | by its kind |
| `profiles` | names | by its named profile |
| `regions` | names | by its region |
| `integrations` | numbers | if the integration brought it in; not a chained one |

An empty kind fits every session. All kinds, the section and the search must fit.

## What a session has to copy

| | Single Sign-On | Federated | Chained | IAM User |
|---|---|---|---|---|
| Account Number | yes | of the role | of the role | – |
| Role Arn | – (R6) | yes | yes | – |
| Profile name | yes | yes | yes | yes |
| Web Console Url | yes | yes | yes | – |

## Console. Only in memory, one for each session

waits for a login or a code → waits for keys → waits for the address → gone. Cancelling the login, logging out or a failure ends it. A second request while one runs changes only whether it is opened or copied.
