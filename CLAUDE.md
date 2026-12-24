# CLAUDE.md

Guidance for coding agents working in this repository. Paguri is a Rust-native
GPUI desktop app that signs in to AWS and hands out temporary credentials. It
works like Leapp and has its own look.

## Sources of truth

Read these before changing code. When they conflict with this file, they win.

| Document | Holds |
|---|---|
| [`.specify/memory/constitution.md`](.specify/memory/constitution.md) | The rules every change must keep. Overrides all other guidance. |
| [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) | Crates, chosen dependencies, data and where it is kept, milestones and their order. |
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | Commit messages, branch names, releases. |
| [`docs/DESIGN-SYNC.md`](docs/DESIGN-SYNC.md) | Keeping specs in step with `../shoal-design`. |
| `specs/<NNN>-<slug>/` | The feature being built: `spec.md`, `plan.md`, `tasks.md`. The current one is in `.specify/feature.json`. |

## Non-negotiables (short form of the constitution)

1. **Core crates never depend on GPUI.** Only `paguri_ui` and `paguri` may use
   `gpui-kit`. Views and the tray render state and send commands; they never
   call AWS.
2. **Core behavior ships with tests in the same change.** No test uses the
   network or a real AWS account.
3. **Secrets only in the OS keychain.** The one exception is the short-lived key
   of a started session in the AWS credentials file. A SAML login stays in the
   browser profile Paguri made (012) and is never read. Never in a log, an error,
   the workspace file or a test fixture. Wrap them in `secrecy` types.
4. **The user's AWS files are theirs.** Never change an entry Paguri did not
   write without the user's agreement and a copy. Keep the rest byte for byte.
5. **Honest to AWS.** Paguri calls itself Paguri. No telemetry.
6. **Works like Leapp, own code.** When behavior is unclear, do what Leapp does
   (its documentation is at <https://docs.leapp.cloud/latest/>). Never copy its code.
7. **Library types stay inside their wrapper crate.**
8. **Simplicity.** A new crate, trait or abstraction needs a second concrete
   use. A new dependency must be used in the same change and pinned in
   `[workspace.dependencies]`; prefer the one `docs/ARCHITECTURE.md` names.

Also: `unsafe` is forbidden; macOS, Windows and Linux are all supported.

Never sign in to a company AWS account from a development build. Use a personal
one (see "Test account" in `docs/ARCHITECTURE.md`), and never commit real account
numbers, start URLs or names: use `111122223333` and Example Corp.

## How to work

Use judgment on trivial tasks.

### 1. Think before coding

- State your assumptions. If a request has more than one reasonable reading,
  name them instead of silently picking one.
- If something is unclear, stop and ask. If a simpler approach exists, say so.
- **Exception:** when `spec.md`, `plan.md` or `tasks.md` already decides a
  question, follow it and do not ask again. Ask only about what they leave open
  or get wrong, and propose fixing the spec rather than drifting from it.

### 2. Simplicity first

- Write the minimum code that solves the problem. No unrequested features,
  options, configurability or "future-proofing".
- No single-use helpers, traits or generics. Three similar lines beat a
  premature abstraction.
- If you wrote 200 lines and it could be 50, rewrite it.

### 3. Surgical changes

- Touch only what the task needs. Match the surrounding style, naming and
  module layout, even where you would do it differently.
- Do not refactor, reformat or "improve" adjacent working code. Mention
  unrelated problems instead of fixing them in the same change.
- Remove imports, functions and files your change made unused; leave
  pre-existing dead code alone unless asked.
- Every changed line should trace back to the request.

### 4. Goal-driven execution

- Turn the task into checks you can verify: "fix the bug" becomes "write a test
  that reproduces it, then make it pass"; "add validation" becomes "tests for
  the invalid inputs, then make them pass".
- For multi-step work, state a short plan with a check for each step, and loop
  until every check passes.
- Do not report a task as done until the quality gates pass. If something is
  skipped or still failing, say so plainly with the output.

## Quality gates

Run before declaring any change done (toolchain pinned in
`rust-toolchain.toml`):

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

While iterating, scope to the crate you touch (`cargo test -p paguri_core`), then
run the full gates once at the end. Clippy forbids `dbg!` and `todo!`.

For visual work, compare the real window with the image in
`../shoal-design/paguri/exports/`.

## Spec Kit workflow

Each milestone is one feature under `specs/<NNN>-<slug>/`, built on branch
`<type>/<NNN>-<slug>`: specify → plan → tasks → implement (skills in
`.claude/skills/speckit-*`).

- Implement tasks in order and tick them in `tasks.md` as they are done.
- Specs describe behavior; structure lives in `docs/ARCHITECTURE.md`. When a
  change alters the architecture (new crate, dependency, data flow), update
  that document in the same change.
- A plan that breaks a constitution principle must name it and justify it in
  its Complexity Tracking section.
- Screens come from `../shoal-design`; record the design commit in the spec's
  **Design reference** line.

The `speckit-*` skills are generated by Spec Kit and overwritten on update, so
do not edit them. Where they differ from these rules, these rules win:

- `speckit-tasks` calls tests optional. Here, a task that adds core behavior
  includes its test, and one that adds interactive UI includes a GPUI window
  test.
- `speckit-implement` checks and extends ignore files. Skip that step unless a
  task produces files that `.gitignore` should cover.
- `speckit-specify` says a hook creates the branch. No hook is registered here,
  so it creates none; name the branch as described above.
- `speckit-plan` dispatches a research agent per unknown. Research directly, and
  use a subagent only for a large, independent investigation.

## Git

- Conventional Commits, checked by `.githooks/commit-msg` and CI:
  `<type>(<scope>): <subject>`, imperative, lower-case, no period, ≤ 72 chars,
  spec number at the end: `feat(core): edit the aws credentials file (002)`.
- Scopes: crate name without `paguri_` (`core`, `aws`, `service`, `ui`), `app`,
  `spec`, `design`, `deps`, `release`. Specs use `docs(spec)`.
- Commit or push only when asked. Never commit on `main`; rebase rather than
  merge; never commit secrets or `target/`.
