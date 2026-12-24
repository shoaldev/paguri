# Quickstart: credential_process

Tests, without a network and AWS: `cargo test --workspace`. The app with the data of a development build: `cargo run -p paguri`.

With AWS only the personal account, **never a company's**. Copy `~/.aws` first. What should happen is in [contracts](./contracts/).

## The command alone

```sh
cargo build -p paguri
target/debug/paguri session generate 1; echo "exit $?"      # the app is closed: one sentence, exit 1
```

## By hand

Choose `credential-process-method` in Options and start a session with the profile `p`.

| | Expected | Result |
|---|---|---|
| `cat ~/.aws/config ~/.aws/credentials` | the entry in the first, none in the second | |
| `aws configure export-credentials --profile p`; `aws sts get-caller-identity --profile p` | keys; the account | |
| The same from a program with the Go SDK, or Terraform | works | |
| `time` of `paguri session generate <number>`, release build, second run (SC-001) | under 100 ms | |
| A Terraform run, or the loop below, longer than one set of keys (SC-002) | no error | |
| Sleep past the end of the keys, wake up, ask at once | keys, after some seconds | |
| Take the network away until the keys end, ask | the sentence | |
| Stop the session; ask with its number | the sentence; the config file is as before | |
| Quit; `kill -9` and start again | no entry left | |
| Change the method with two active sessions | the question; then no entry in either file | |
| `[default]` with a region of your own, the same one; another one | no question; the question and a copy | |
| The app in a folder with a space | works | |
| Move the app while it runs, start a session | the message | |
| Another user of the computer: `nc -U` with the path of the socket, and the command (SC-003) | refused | |
| `sudo` with the command | no keys | |
| Windows: PowerShell and `cmd`, the CLI and Terraform; from another account | works; refused | |

A program that keeps its keys, as Terraform does, needs one process:

```sh
python3 -c '
import boto3, time
sts = boto3.Session(profile_name="p").client("sts")
while True: sts.get_caller_identity(); print(time.ctime(), flush=True); time.sleep(60)'
```

A role with sessions of 15 minutes makes this short.
