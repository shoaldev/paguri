# Data model: First release

| Field | Where | Meaning |
|---|---|---|
| `Workspace.look_for_versions` | `workspace.json` | On unless turned off; written only when off |
| `Workspace.told_version` | `workspace.json` | The last version the person was told of; absent before the first |
| `Snapshot.newer` | memory | The newest version that suits, if it is above the running one |
| `instance.proof` | the folder of Paguri | 32 hexadecimal digits, new for each start. First word of each answer over the socket |

**Next look**: at the start; 24 hours after an answer; 1 hour after a failure; at once when it is turned on.

**Which versions suit** ([semver](https://semver.org) order, tags `v<version>`): above the running one; without a suffix, unless the running one has a suffix.
