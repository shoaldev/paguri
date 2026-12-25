# Contract: commands

| Command | Output | Exit code |
|---|---|---|
| `paguri --version` | `paguri <version>` | 0 |
| `paguri erase` | on standard error: what would go, and `paguri erase --yes` | 1 |
| `paguri erase --yes` | `Everything of Paguri is removed. Now remove the app.` Also when there was nothing | 0 |
| the same while Paguri runs | on standard error: `Paguri runs. Quit it first, then try again.` | 1 |
| the same after a failure | on standard error: why. What could not be removed is still listed, so it can be tried again | 1 |

On Windows the program has no console: the output is seen only through a pipe, as in `paguri --version | more`.

## Request to GitHub

`GET https://api.github.com/repos/shoaldev/paguri/releases?per_page=30`, `User-Agent: Paguri`, no body, no cookie, no number of the installation. Of the answer only `tag_name` is read.
