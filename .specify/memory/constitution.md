# Paguri Constitution

Paguri is a Rust-native desktop app that signs in to AWS and hands out temporary credentials to the
tools a person already uses. Architecture is described in `docs/ARCHITECTURE.md`; this document
holds the rules every change must keep.

## Core Principles

### I. Core crates do not depend on GPUI

Logic lives in `paguri_core`, `paguri_aws` and `paguri_service`, which MUST NOT depend on
`gpui-kit` or any GPUI crate. Only `paguri_ui` and the `paguri` binary may. Views and the tray are
thin: they render state owned by `paguri_service` and send commands to it. They never call AWS and
never hold a secret, except text the user is typing.

### II. Core logic is tested

Every behavior added to a core crate MUST come with a unit or integration test in the same change.
Tests never use the network or a real AWS account. UI code is covered by GPUI window tests where the
behavior is interactive (focus, input, selection); layout is checked by running the app.

### III. Secrets stay where they belong

Long-term access keys, SSO tokens and saved MFA sessions MUST be stored only in the operating
system's keychain. If there is none, Paguri says so and keeps nothing; it never falls back to a file.
A login on the page of a company (`012`) is kept by the browser, in a browser profile that only Paguri
uses; Paguri never reads, copies or logs it, and can remove it. What such a page sends to AWS is held
in memory and used once.
The one thing written to disk is the short-lived key of a session the user started, in the AWS
credentials file, when that method is chosen, and it is removed when the session stops. A secret MUST
NOT appear in a log, an error message, the workspace file or a crash report.

### IV. The user's AWS files are theirs

Paguri MUST NOT change or delete anything in the AWS files that it did not write, unless the user
agreed to it for that profile and a copy of the file was kept. The rest of the file stays the same,
byte for byte. A file that cannot be read or parsed is never written.

### V. Honest about itself

Paguri identifies itself to AWS as Paguri and never as another program. It talks to AWS and to the
place it checks for updates, and to nothing else. No telemetry.

### VI. Works like Leapp, with our own code

Layout, names and actions follow Leapp, so its users have nothing new to learn; differences are
listed in the design repository's README with their reason. Code, text and artwork are our own:
nothing is copied from Leapp.

### VII. External libraries stay behind our own types

AWS SDK, keychain and tray types MUST NOT appear in the public API of the crate that wraps them.

### VIII. Simplicity

Add a crate, trait or abstraction only when a second concrete use exists. Add a dependency only when
it is used in the same change, and pin it through `[workspace.dependencies]`.

## Quality Gates

A change is mergeable when all of these pass on the pinned toolchain (`rust-toolchain.toml`):

- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`

`unsafe` is forbidden workspace-wide. Supported platforms are macOS, Windows and Linux.

## Development Workflow

Each milestone in `docs/ARCHITECTURE.md` is one Spec Kit feature under `specs/<nnn>-<name>/`,
developed on its own branch: specify, plan, tasks, implement. Small milestones may skip the optional
clarify and analyze steps. Specs describe behavior and refer to `docs/ARCHITECTURE.md` for structure
instead of repeating it; when a feature changes the architecture, that document is updated in the
same change.

## Governance

This constitution overrides other project guidance where they conflict. Amending it requires a change
that states the reason and updates any spec or document the amendment contradicts. A plan that
violates a principle MUST name the violation and justify it in its Complexity Tracking section.

**Version**: 1.1.0 | **Ratified**: 2026-12-23 | **Last Amended**: 2026-12-24
