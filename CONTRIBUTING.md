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

## Site and docs

The home page and the docs are in `site/` (Node.js 22 or newer); each docs page is an MDX file in
`site/content/docs`. Describe only what a release does: the rest goes on the page "Not supported yet". A
change of a label, a message or a default in the app changes its page in the same commit.

```sh
cd site
npm ci
npm run dev      # http://localhost:3000/paguri/
npm run build    # the static site, in dist/client
```

The pictures of the app are of `cargo run -p paguri_ui --example samples`, never of a real account.

After a release, `release.yml` starts `pages.yml` on `main`, which deploys the site and
`assets/site/install.sh` to GitHub Pages. It can also be run by hand (Actions › Pages › Run workflow).

## Versioning and releases

Paguri uses [Semantic Versioning](https://semver.org). Before 1.0, a minor
bump (`0.x.0`) may break things. Pre-releases carry a suffix:
`0.2.0-alpha.1`, `0.2.0-beta.1`, `0.2.0-rc.1`.

1. On an up-to-date `main` with a passed CI: `scripts/release.sh 0.1.0-alpha.1`. It sets the version, writes
   `CHANGELOG.md`, commits and tags. This is the one commit made on `main` itself.
2. `git push origin HEAD v0.1.0-alpha.1`.
3. `release.yml` builds, signs and checks the packages, waits for CI and publishes them. If it fails, the
   release stays a draft: fix the cause and run the failed jobs again, or delete the draft and the tag.

The signing keys are secrets of the repository; [011, quickstart 1](specs/011-release/quickstart.md) makes them.
