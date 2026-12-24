# Data model: Named profiles and Options

Nothing new is stored. Adds to [002](../002-aws-files/data-model.md).

## Named profile (`workspace.json`)

| | Rules |
|---|---|
| name | letters, digits and `. _ - / @ + :`; not empty; each once; upper and lower case differ |
| `default` | always there; cannot be renamed or deleted |
| number of sessions | counted from the sessions, not stored; without those that a logout remembers |

## Options (`workspace.json`)

| Field | Rules |
|---|---|
| `default_region` | letters, digits and `-`; not empty; `us-east-1` in a new workspace |

## Changes of the workspace

Each is saved as a whole or not at all.

| Change | In | Rules |
|---|---|---|
| use a profile. **New** | session, name | adds the name if it is new; the session must exist |
| set the default region. **New** | region | existing sessions stay |
| add, rename, delete a profile | | as in 002 and 005 |

## A session whose profile or region changes

```mermaid
stateDiagram-v2
  Inactive --> Inactive: change
  Active --> Pending: change, the old entry goes
  Pending --> Pending: change, starts anew
  Pending --> Active: keys are there and nothing foreign is in the way
  Pending --> Inactive: foreign entry, the question is shown
  Inactive --> Pending: Replace
  Active --> Inactive: another one with the same profile became active
```

A change to the value it has already does nothing.
