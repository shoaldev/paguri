# Implementation Plan: IAM Role Chained and IAM User

**Branch**: `feat/007-chained-iam-sessions` | **Date**: 2026-12-24 | **Spec**: [spec.md](./spec.md)

## Summary

Two more kinds of session in the form of 012. An IAM User keeps its access keys in the keychain and gets keys of 12 hours, with an MFA code if it has a device; those are kept in the
keychain too. An IAM Role Chained gets the keys of its assumer, without starting it, and assumes its role with them for one hour. What the assumer needs first, a login or a code, the
chained session waits for in the way that 005 and 012 built. Edit Session gets Test credentials.

## Technical Context

**Language/Version**: Rust 1.100.1, edition 2024

**Primary Dependencies**: those of 012; `aws-sdk-sts` is there and gets two more calls. Nothing new

**Storage**: access keys and the keys obtained with a code in the keychain, one entry for each session; the rest in `workspace.json`

**Testing**: `cargo test`; the stand-in for AWS and the keychain in memory of 003, window tests without a display

**Target Platform**: macOS, Windows, Linux

**Project Type**: desktop app

**Performance Goals**: a start needs one call to AWS more than its assumer; the wait is for AWS

**Constraints**: no secret leaves the keychain except to sign a request; a renewal never opens a dialog by itself; one code is used once

**Scale/Scope**: tens of sessions made by hand, hundreds of possible assumers after a sync

## Constitution Check

*Checked before research and again after design: no violation.*

| Principle | Holds? | How |
|---|---|---|
| I. Core crates without GPUI | yes | Keys, codes and waiting are in `paguri_service`. The window holds the secret and the code only while they are typed. |
| II. Core logic is tested | yes | Forms of values and deletion with unit tests; the calls with the stand-in; codes, chains and restarts with service tests; dialogs with window tests. |
| III. Secrets | yes | Access keys, also their ID, are only in the keychain, written after the session and deleted before it (research R4). They travel in `secrecy` types. Without a keychain nothing is saved. |
| IV. AWS files | yes | Written through 002, unchanged. |
| V. Honest about itself | yes | An empty Role Session Name says Paguri and the user of the computer. Only STS is called. |
| VI. Works like Leapp | yes | Same fields and names. Differences: research R8 and R9. |
| VII. Libraries behind our types | yes | STS stays in `paguri_aws`; it takes and gives `Keys` and `AccessKeys`. |
| VIII. Simplicity | yes | No new crate, trait or dependency. The commands of the federated form become those of every form instead of being repeated twice. |

## Project Structure

### Documentation (this feature)

```text
specs/007-chained-iam-sessions/
├── spec.md, plan.md, research.md, data-model.md, quickstart.md
├── contracts/service.md, contracts/window.md
└── tasks.md                           # by /speckit-tasks
```

### Source Code (repository root)

```text
crates/
├── paguri_core/src/
│   ├── session.rs                  # both kinds, Draft, checks of ARN, device, session name
│   ├── keys.rs                     # AccessKeys; Keys can be read by the other core crates
│   ├── list.rs                     # role of a chained session
│   └── workspace.rs                # add and edit a draft, assumers, delete with those that start from it
├── paguri_aws/
│   ├── src/iam.rs                  # new: keys of a user, keys of a role
│   ├── src/lib.rs, saml.rs         # errors; reading the answer of STS is shared
│   ├── src/stand_in.rs             # which key signed a request
│   └── tests/iam.rs                # new
├── paguri_service/
│   ├── src/iam.rs                  # new: the keychain entry, the source of both kinds
│   ├── src/codes.rs                # new: sessions that wait for a code
│   ├── src/keychain.rs, sso.rs     # work on a thread that may wait: used twice now
│   ├── src/lib.rs, sessions.rs, integrations.rs, addresses.rs   # commands; the place of a chained session
│   └── tests/iam.rs                # new; common/, sessions.rs, federated.rs, integrations.rs, secrets.rs
├── paguri_ui/
│   ├── src/session_form.rs, fields.rs   # access method, the new fields, Test credentials
│   ├── src/mfa_code.rs             # new: the dialog for the code
│   ├── src/table.rs                # Create Chained Session
│   ├── src/action_bar.rs, sidebar.rs, window.rs, messages.rs, notifications.rs, tests.rs
│   └── examples/samples.rs
└── paguri/src/main.rs              # the source of keys, the name of the user
```

**Structure Decision**: the crates of `docs/ARCHITECTURE.md`. That document changes with the code: `aws-sdk-sts` is used by 007 too, the keychain has one entry for each IAM User with both sets
of keys, and what is built so far.

## Order and risks

1. `paguri_core`, then `paguri_aws`.
2. The form for every draft: 012 must work as before with the new commands.
3. IAM User (story 2) before IAM Role Chained (story 1): a chain through a user needs the codes. Both are P1.
4. The chain: first the place where a session waits, for all four kinds, then the source, then the menu.
5. Story 3: Edit, Test credentials, deletion with those that start from it.
6. By hand ([quickstart.md](./quickstart.md)).

| Risk | What then |
|---|---|
| The names of the errors for a wrong code and for wrong keys are not in the documentation (research R3) | tried first with the personal account, before the mapping is written; the sentences hold for each cause |
| Waiting for a login was built for sessions that log in themselves; logout, renewal and the end of a login ask for it in many places | one function answers for all kinds; a service test for each place with a chained session |
| A code is refused because it was used already | the dialog asks for a new one; the test of an IAM User uses none (R8) |
| The commands of 012 change | its tests stay and are only adapted to the new names |

## Complexity Tracking

Nothing to justify.
