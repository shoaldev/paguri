# Quickstart: Named profiles and Options

Without an account:

```sh
cargo run -p paguri_ui --example samples
```

The samples write a foreign entry `billing-audit` into their own AWS files in `target/paguri-samples`, for the Replace question.

Tests, without a network: `cargo test --workspace`.

## By hand, with the personal test account

As in `docs/ARCHITECTURE.md`, **never a company's**. Copy `~/.aws` first. What should happen is in
[contracts/window.md](./contracts/window.md).

| | Expected | Result |
|---|---|---|
| Change dialog, Options, Replace question beside `../paguri-design/exports/SessionActions.png` card 5, `Options.png`, `Profiles.png` | same layout, labels, colors, but for the title Options and the duration (research R5, R9) | |
| The same with the keyboard alone | the focus is always visible | |
| Active session, Change, Named Profile, a new name | active again under it; the old entry is gone from `~/.aws/credentials` | |
| Two sessions with one profile: start one, then the other, with a watch (SC-002) | under five seconds; the message names both | |
| Rename a used profile, delete another | sessions follow; they go to `default` | |
| An own entry with the name of the profile, then start | the question; after Replace the copy has the old entry | |
| An own `[profile x]` with `sso_*` lines in the config file | the question; only those lines go | |
| Change the default region, add a role in AWS, sync | only the new session has it | |

## Tools (SC-001)

With a KMS key of the test account and a session active under `shop-prod`:

```sh
printf 'a: 1\n' > plain.yaml
sops encrypt --kms "$KMS_ARN" --aws-profile shop-prod plain.yaml > secret.yaml
grep aws_profile secret.yaml          # shop-prod
sops decrypt secret.yaml              # without AWS_PROFILE
AWS_PROFILE=shop-prod kustomize build --enable-alpha-plugins --enable-exec .   # with ksops
AWS_PROFILE=shop-prod terraform plan  # with a data source aws_caller_identity
docker run --rm -v ~/.aws:/root/.aws:ro -e AWS_PROFILE=shop-prod amazon/aws-cli sts get-caller-identity
docker run --rm -v ~/.aws:/root/.aws:ro -v "$PWD:/w" -w /w ghcr.io/getsops/sops:v3.13.3 decrypt secret.yaml
```

The tag of the sops image was not checked; take one that exists. Mount the folder, not the file (research R10). Then switch to the other role with the same profile and run them again without
changing anything.

| Tool | On the computer | In a container |
|---|---|---|
| AWS CLI | | |
| sops | | |
| kustomize with ksops | | |
| Terraform | | |
