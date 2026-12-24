# Contract: signing in

`paguri_service::sso::Sso`. Cheap to clone; every call is a future, and dropping it cancels.

| Call | Does | Fails with |
|---|---|---|
| sign in (integration, function for the code) | checks that there is a keychain, registers as Paguri, hands over the code and the address, waits, keeps the sign-in | access denied, timed out, wrong input, keychain unavailable, … |
| roles (integration) | every account and role; 5 requests at a time | not signed in, … |
| keys (integration, account, role) | temporary keys | not signed in, access denied, wrong clock, … |
| sign out (integration) | ends the sign-in at AWS and removes it from the keychain | the keychain cannot remove it, or AWS could not be told |

- The caller opens the browser. The address is always `https://`.
- While waiting: at the pace AWS gives, 5 seconds slower after each "slow down". A lost network does not end the wait.
- Sign out removes the sign-in from the keychain also when AWS cannot be reached, and then says so.
  Keys that were handed out stay valid until they end; that is how AWS works.
- `Sso::source` is the source of keys of the service. Kinds of session that 007 builds are refused.

## Changes to the service of 002

| | |
|---|---|
| Command: add an integration | alias, start URL, region |
| Event Changed | also has the integrations |
| Source of keys | also gets the workspace, to find the integration |
| Failures | one of the kinds of [data-model.md](../data-model.md); `Error::kind` tells which |
