# Contract: updates

## Requests

All `GET`, `User-Agent: Paguri`, nothing else.

1. `https://api.github.com/repos/shoaldev/paguri/releases?per_page=30`: once a day, or on "Check now". `tag_name` and `assets[].name` are read.
2. `https://github.com/shoaldev/paguri/releases/download/v<version>/<file>` for `SHA256SUMS.txt`, `SHA256SUMS.txt.minisig` and the package, and where GitHub sends on to.

## Helper

`<folder>/update/helper update-helper <folder>/update/pending.json`, before anything else of the program. Not for people.

1. Waits for the end of its standard input.
2. Renames the app to `<app>.previous` and the new one to the app. A failure is undone.
3. After "Restart to update": starts it and watches it for 10 seconds. An end with an error puts the old one back.
4. Writes `result.json` after a failure, before it starts the old one.
5. Removes `<app>.previous`, `pending.json` and itself.

## Window

Message, once for each version: "Paguri X is ready", with "Restart to update"; or "Paguri X was not installed", why, with "Open page"; or that of 011.

Options › General › Updates:

| | |
|---|---|
| The option | "Install updates automatically"; for an install that is only told "Check for a new version once a day" |
| Buttons | "Check now"; by stage "Download", "Restart to update"; with every newer version "What is new" and "Skip this version" |
