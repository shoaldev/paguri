# Data model: IAM Role Federated

Adds to [002](../002-aws-files/data-model.md) and [006](../006-named-profiles/data-model.md).

## Login address (`workspace.json`). New

| Field | Rules |
|---|---|
| `id` | from the counter that sessions and integrations use |
| `url` | begins with `https://`, has a host, no spaces, no user name in it; each once |
| `logged_in` | a login worked and has not been found ended |

## Session, kind `federated`. New

| Field | Rules |
|---|---|
| `address` | the number of a login address that exists |
| `role_arn` | `arn:aws:iam::<12 digits>:role/<path and name>` |
| `provider_arn` | `arn:aws:iam::<12 digits>:saml-provider/<name>`, **the same account** as the role |

Alias, profile, region and pin as for every session. The table shows the last part of the role ARN as the role, and "IAM Role Federated" as the provider.

## Browser profile. New

The folder `saml/<number of the address>` beside `workspace.json`. The browser writes it. Paguri makes it (readable only by the user), notes in it which browser
it belongs to, and deletes it; it never reads the rest.

## Login response. New, only in memory

| | |
|---|---|
| text | in a `secrecy` type; no `Debug` output; dropped after one use |
| roles | pairs of role ARN and provider ARN; may be empty (research R8) |

## Changes of the workspace

Each is saved as a whole or not at all.

| Change | In | Rules |
|---|---|---|
| add a federated session | alias, profile, region, url, role, provider | adds profile and address if they are new |
| edit a federated session | session, the same | the same; the old address stays |
| add an address | url | |
| edit an address | address, url | sessions follow; `logged_in` becomes false |
| delete an address | address | refused if sessions use it, with their names |
| note a login | address, yes or no | |

## Login of an address

```mermaid
stateDiagram-v2
  LoggedOut --> Window: start
  LoggedIn --> Silent: start or renewal
  Silent --> LoggedIn: response
  Silent --> Window: start, nothing after 15 s
  Silent --> LoggedOut: renewal, nothing twice in a row; notification
  Window --> AfterLogin: the login was sent, Continue, or the browser ended
  Window --> LoggedOut: cancelled
  AfterLogin --> LoggedIn: response
  AfterLogin --> LoggedOut: nothing after 30 s
  LoggedIn --> LoggedOut: log out, or another url
```

AfterLogin is without a window, as Silent. One browser for each address at a time; one window for all.
