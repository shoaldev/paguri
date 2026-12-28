# Quickstart: Automatic updates

## 1. Without a release

```sh
cargo test -p paguri_service updates
cargo run -p paguri_ui --example samples     # says that 99.0.0 is out; Options › General › Updates
```

A development build asks nobody.

## 2. With two releases (owner)

1. Publish a version with this feature, N, and install it with `install.sh` on macOS and Linux.
2. Publish N+1. In N: Options › General › Updates › Check now.
3. Expected: "Paguri N+1 is ready". Start a session, choose "Restart to update": the session is named; after it, N+1 runs, and the keychain does not ask.
4. The same again with Quit in place of the restart: nothing starts; the next start is N+1.
5. `credential-process-method`: `aws sts get-caller-identity` works after the update.
