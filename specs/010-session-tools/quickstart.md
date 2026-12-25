# Quickstart: Session tools

```sh
cargo test --workspace
cargo run -p paguri_ui --example samples
```

The samples answer for AWS; Open Web Console opens an address of AWS with a made-up token, which AWS refuses.

## First: what AWS answers

By hand, with the personal test account, never a company's.

| Try | Expected | Result |
|---|---|---|
| Open the console of a Single Sign-On session | it opens: `POST` works (R1) | |
| 12 hours in Options, a role with a maximum of one hour | it opens (R2) | |
| A chained session | it opens (R2) | |
| Region `eu-west-1` | the console is there | |

## By hand

| Try | Expected | Result |
|---|---|---|
| Ctrl or Command and click, with a watch | within three seconds (SC-001); the session stays inactive | |
| The same, logged out | the login, then the console | |
| Another account is open in the browser | AWS asks to sign out first | |
| Copy each entry and paste it | FR-003; a warning for the address | |
| Filter, save, restart, click the segment | the same rows | |
| Hide a column, restart | it stays hidden | |
| A Leapp user finds each (SC-002) | without being told | |
| Compare filters, columns and Copy with a running Leapp | labels as there | |
