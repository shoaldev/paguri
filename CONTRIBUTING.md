# Contributing

## Commit messages

Paguri follows [Conventional Commits 1.0](https://www.conventionalcommits.org/en/v1.0.0/).
The changelog and release notes are generated from commit subjects, so the
format is checked: locally by `.githooks/commit-msg`, and on every pull request
by CI.

```
<type>(<scope>)!: <subject>

<body: what changed and why, wrapped at 72>

<footer: BREAKING CHANGE: …, Refs: #123, Co-Authored-By: …>
```

**Subject**: imperative mood, lower-case first word, no trailing period, at
most 72 characters including the prefix. Spec numbers go at the end in
parentheses, e.g. `docs(spec): specify the main window (004)`.

**Types**

| Type       | Use for                                             | Changelog section |
| ---------- | --------------------------------------------------- | ----------------- |
| `feat`     | a user-visible feature                              | Features          |
| `fix`      | a user-visible bug fix                              | Bug fixes         |
| `perf`     | a performance improvement                           | Performance       |
| `refactor` | code change with no change in behaviour             | Refactoring       |
| `docs`     | documentation and specs (`docs(spec)` for `specs/`) | Documentation / Specifications |
| `test`     | tests only                                          | Tests             |
| `build`    | Cargo, dependencies, toolchain                      | Build             |
| `ci`       | GitHub Actions workflows                            | CI                |
| `style`    | formatting only                                     | (hidden)          |
| `chore`    | anything else; `chore(release)` for version bumps   | Miscellaneous     |
| `revert`   | reverts an earlier commit                           | Reverts           |

**Scopes** (optional): a crate without its `paguri_` prefix (`core`, `aws`, `service`, `ui`), or `app` for
the `paguri` binary, `spec`, `design`, `deps`, `release`.

**Breaking changes**: add `!` after the type/scope and a `BREAKING CHANGE:`
footer that explains the migration.

Enable the local hook once per clone:

```sh
git config core.hooksPath .githooks
```

## Branches

- `main` is always releasable; CI must pass before merging.
- Work on short-lived branches named `<type>/<short-description>`, where
  `<type>` is one of the commit types above and `<short-description>` is
  lower-case kebab-case (`fix/title-bar-drag`, `refactor/theme-tokens`,
  `docs/design-screens`).
- A spec milestone uses the same form, with the spec's directory name as the
  description: `<type>/<NNN>-<slug>`, the type its main commits will have
  (`specs/004-main-window/` is built on `feat/004-main-window`). The number ties
  the branch to its spec, as the `(004)` at the end of commit subjects does.
- Prefer rebasing onto `main` over merge commits; squash fix-up commits
  before merging so every commit on `main` follows the convention.

## Versioning and releases

Paguri uses [Semantic Versioning](https://semver.org). Before 1.0, a minor
bump (`0.x.0`) may break things. Pre-releases carry a suffix:
`0.2.0-alpha.1`, `0.2.0-beta.1`, `0.2.0-rc.1`.

Packaging and the release steps are added by `specs/011-release`.
