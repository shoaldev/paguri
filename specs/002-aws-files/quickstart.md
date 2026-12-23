# Quickstart: Sessions and safe AWS files

No program yet: the tests are the way to try it.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

| Command | Shows |
|---|---|
| `cargo test -p paguri_core --test round_trip` | 10,000 generated files are the same after adding and removing an entry (SC-001) |
| `cargo test -p paguri_core --test processes` | two processes lose no change in 1,000 tries; a killed one leaves a whole file (SC-002, SC-003) |
| `cargo test -p paguri_service --test sessions` | the four user stories |
| `cargo test -p paguri_service --test secrets` | no key in an error, an event or `workspace.json` (SC-004) |

No test touches `~/.aws`: each has its own folder, and the paths are passed in, not read from the environment.

## Against the real AWS CLI

By hand, once before merging, because CI does not have the same version: write one entry with made-up keys into a
temporary folder with a test that keeps it, then

```sh
AWS_SHARED_CREDENTIALS_FILE=<folder>/credentials AWS_CONFIG_FILE=<folder>/config \
  aws configure list --profile shop-prod
```

Expected: the access key and the region come from the entry. `aws configure list` makes no request for such keys.
The same with `role_arn` in the config file, before and after agreeing to the question.

Done on 2026-12-23 with aws-cli 2.43.1 on macOS, with a small program that calls `paguri_core`:

| Config file | Result |
|---|---|
| with `role_arn` | the CLI ignores the entry and tries to assume the role (it fails, since the endpoint is a closed port) |
| after agreeing | the access key of the entry, the region `ap-southeast-1` of the entry, not `us-east-1` of the config file |

The other profile still worked, the copy was the same as the config file before, and the credentials file was the
same as before once the entry was taken out.

## The three systems

CI runs the gates on macOS, Windows and Linux (FR-014). Links, modes and the read-only check are tested only where
the system has them.
