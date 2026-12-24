# Quickstart: AWS Single Sign-On from the command line

Only with the personal test account of `docs/ARCHITECTURE.md`, never with a company's.

```sh
cargo run -p paguri_service --example sso -- https://d-1234567890.awsapps.com/start eu-west-1
```

1. The browser opens. The code on the page and in the terminal are the same; the page names **Paguri**. Allow access.
2. The accounts and roles are listed. Choose one by its number.
3. In another terminal: `aws sts get-caller-identity --profile paguri-dev` names the role.
4. Press Enter: the profile is gone from `~/.aws/credentials` and the rest of the file is as before.

A third argument is the name of the profile. `Ctrl-C` cancels while the browser is open. To sign out:

```sh
cargo run -p paguri_service --example sso -- sign-out https://d-1234567890.awsapps.com/start eu-west-1
```

## To check by hand

| | Expected | Result |
|---|---|---|
| The four steps, with a watch (SC-001) | under two minutes | |
| Run it again | no browser (story 2) | |
| `can be extended` in the output after signing in (SC-004) | yes or no; write it into `research.md` R2 | |
| If yes: run it again after the access token ended | no browser | |
| Deny in the browser | "Access was not allowed" | |
| A wrong region, a wrong URL | "There is no portal at this address" | as expected |
| Sign out, run it again | the browser opens | |

Done on 2026-12-24 on macOS, without an account: a portal and a region that do not exist, and a proxy that is not
there, give the right sentence; the keychain keeps, replaces and removes a value of 6,000 characters.

Everything else is in the tests, which use no network: `cargo test --workspace`.
