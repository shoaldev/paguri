# Data model: Main window

Everything about sessions comes from `Snapshot` of `paguri_service` ([002](../002-aws-files/data-model.md),
[003](../003-sso-login/data-model.md)) and is not copied into a model of its own.

## What the window holds itself (FR-009)

| Field | Kind | Rules |
|---|---|---|
| snapshot | the last one received | replaced as a whole |
| section | All Sessions, Pinned | All Sessions at start; not kept |
| search | text | empty at start; not kept |
| sort | none, or column and direction | none at start; not kept |
| selected | session id or none | none as soon as its row is not shown |
| layout | see below | kept |

## Rows (`paguri_core::list`)

In: the sessions with their states, section, search, sort. Out: their positions, in the order shown.

1. Section: Pinned keeps those with a pin.
2. Search: split at spaces; each word must be part of alias, role, profile or region, without regard to case. Nothing
   but spaces matches all.
3. Order: active before the others; then the sort; then the order of the workspace. Text is compared without regard to
   case.

| Column | Shows |
|---|---|
| Session | alias |
| Role | the role of Single Sign-On; empty for the others until 007 |
| Provider | AWS Single Sign-On, IAM Role Chained, IAM User |
| Named Profile | profile |
| Region | region |

A click on a column: ascending → descending → none. Another column begins with ascending.

## What a row shows

| State | Icon at the left | Dot at the right | Action |
|---|---|---|---|
| Inactive | AWS logo; play while selected or under the pointer | grey | Start Session |
| Pending | loading, turning | grey | Stop Session |
| Active | stop, green | green | Stop Session |

## Layout (`window.json`)

| Field | Kind | Rules |
|---|---|---|
| `x`, `y`, `width`, `height` | numbers | of the window when it is not maximized |
| `mode` | windowed, maximized, full screen | |
| `display` | text or none | which display it was on |
| `sidebar` | yes or no | shown; yes at first |

Used only if the display is there, the window is not larger than it, and its center is on it. Otherwise 1080 × 720,
centered. No version number: a file that is not understood means the defaults.
