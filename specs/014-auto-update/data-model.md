# Data model: Automatic updates

| Field | Where | Meaning |
|---|---|---|
| `Workspace.look_for_versions` | `workspace.json` | As in 011; on macOS and Linux now "Install updates automatically" |
| `Workspace.skipped_version` | `workspace.json` | Nothing is said or done about it |
| `Workspace.failed_version` | `workspace.json` | Not downloaded again; the page is still offered |
| `Snapshot.versions.newer` | memory | `Newer`: the version and its `Stage` |
| `Snapshot.versions.check` | memory | `Check`: whether GitHub was asked, and what came of it |
| `Snapshot.versions.installs_itself` | memory | FR-001 |

## `Stage`

| Stage | When | Next |
|---|---|---|
| `Out` | the install is only told, files are missing in the release, or the version failed | |
| `Offered` | found while the option is off | `Downloading` |
| `Downloading` | | `Ready`, `Failed` |
| `Ready` | checked | the restart, or `Failed` |
| `Failed(why)` | the last try | `Downloading` at the next look, after an hour, unless it is `failed_version` or the system refused |

## Folder `update/` beside `workspace.json`

| Name | Holds |
|---|---|
| `files/` | the download; removed at the start |
| `helper` | the copy of the program |
| `pending.json` | what the helper has to do; removed by it at its end. Younger than two minutes: it is at work |
| `result.json` | only after a failure: the version, why, and whether the system refused. Read once |

Beside the app: `.paguri-update-<process>/` with the new version, and `<app>.previous`.
