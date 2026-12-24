# Quickstart: AWS Single Sign-On in the app

Without an account, with a stand-in for AWS that allows access by itself after a few seconds:

```sh
cargo run -p paguri_ui --example samples -- 0     # first run: add an integration
cargo run -p paguri_ui --example samples          # the ten sessions of the design
```

With the personal test account of `docs/ARCHITECTURE.md`, **never a company's**, and the data of a development build:

```sh
cargo run -p paguri
```

Tests, without a network: `cargo test --workspace`.

## As an app bundle (macOS)

macOS shows notifications only for an app bundle (research R10):

```sh
app=target/Paguri.app/Contents
mkdir -p $app/MacOS && cargo build -p paguri && cp target/debug/paguri $app/MacOS/
plutil -create xml1 $app/Info.plist
plutil -insert CFBundleIdentifier -string dev.coris.paguri.dev $app/Info.plist
plutil -insert CFBundleName -string "Paguri Dev" $app/Info.plist
plutil -insert CFBundleExecutable -string paguri $app/Info.plist
plutil -insert CFBundlePackageType -string APPL $app/Info.plist
codesign --force --sign - target/Paguri.app && open target/Paguri.app
```

Not tried yet. If macOS gives no permission to such an app, write it into `research.md` R10.

## To check by hand

What should happen is in [contracts/window.md](./contracts/window.md).

| | Expected | Result |
|---|---|---|
| Form, login window, sidebar beside `../paguri-design/exports/AddIntegration.png` | same layout, labels, colors | |
| Menu of an integration beside `SessionActions.png`, card 4 | same | |
| The same with the keyboard alone | the focus is always visible | |
| **Test account**: from the empty app to `aws sts get-caller-identity` without a profile, with a watch (SC-001) | under three minutes | |
| A wrong URL, a wrong region | said in the form; what was typed is still there; no integration was added | |
| Deny in the browser; close the login window | a message; none | |
| Add a role in AWS, sync; remove it while its session is active, sync | appears; stops and goes | |
| Give a session another region and a pin (006 brings the profile), sync | kept | |
| Sync without a network | the list stays, with a message | |
| Session duration of 15 minutes in IAM Identity Center, one session active | notification with the right local time, Log in works; or the login is extended (003, SC-004) | |
| Let it end | sessions stop, one message, gone from `~/.aws/credentials` | |
| Start one after that | browser, then active | |
| Log out, then sync | sessions go; they come back with region and pin | |
| Delete | gone, also from the keychain | |
| Two integrations with the same URL; log out of one | the other works, or says that its login ended (research R8) | |
| Notifications on macOS (bundle), Windows, Linux | appear; buttons work | |
| A week of daily use by the people who build Paguri (SC-002), with an account whose owner agreed | no way back needed; write down what was missing | |

Regions cannot be changed in the window before 006: for the check, edit `workspace.json` while Paguri is not running.
