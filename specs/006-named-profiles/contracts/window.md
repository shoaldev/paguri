# Contract: profiles and Options in the window

Sizes, colors and labels: `../paguri-design` at `5d8fe10`, the screens named in the spec. Adds to
[004](../../004-main-window/contracts/window.md) and [005](../../005-integrations/contracts/window.md).

## From the person to the service

| Action | Where | Command |
|---|---|---|
| Change, Named Profile | menu of a session, after Start; the bar | Use profile |
| Change, Region | the same | Change session |
| Options | the gear in the top bar | opens the dialog |
| Replace | the question | Start with the agreement |

Change opens as a submenu, with the mouse, with `Enter` and with the arrow key towards it. What a later spec makes work stays out of the menu, as in 004.

## Change Named Profile, Change Region

| | Named Profile | Region |
|---|---|---|
| Field | list with search; "Add a new named profile" always last | list with search; one that is not in the list but in the session is there too |
| Below | "An active session restarts with the new profile." | "An active session restarts in the new region." |

- Buttons: Change, Cancel. `Enter` is Change unless Cancel or the list has the focus, which it opens; `Escape` and × are Cancel.
- "Add a new named profile" puts a text field in place of the list. A wrong name is said below it, and goes when the field changes; the field gets the focus.
- Change without a difference closes the dialog and sends nothing.
- If the session goes meanwhile, the dialog closes.

## The Replace question

"Replace shop-prod?" Buttons: Replace, Cancel; the focus is on Cancel.

| In | Text |
|---|---|
| credentials file | You already have this profile in `~/.aws/credentials`. Starting this session replaces it. |
| config file | Tools read this profile in `~/.aws/config` first. Starting this session takes its role and Single Sign-On settings out; the rest stays. |
| each | A copy is kept in `~/.aws/credentials.before-paguri`. |

With both files both texts appear. The paths are those of the question, never assumed.

## Options

Title Options, tabs General and Profiles with icon above text, Done, which `Escape` and × are too. It opens with General. Everything applies at once.

**General**

| Section | Line | |
|---|---|---|
| Default Region | AWS Region | list with search. "For new sessions. Those you have keep theirs." |
| AWS Credential Generation | Method | credential-file-method. "Works with every tool that reads the AWS files." Fixed here; a list since [009](../../009-credential-process/contracts/window.md) |
| Color Theme | Color | fixed: One Dark Pro |

**Profiles**

- "Add a new named profile" with +; `Enter` adds. A wrong or used name is said below the field, and goes when it changes.
- One line for each: `default` first, then by name; "5 sessions", "1 session", "0 sessions". Rename and Delete, except for
  `default`. The list scrolls.
- Rename puts the name into the field and the focus there; + becomes a check mark named Rename. `Escape` ends it and leaves Options
  open.
- Delete asks: "Delete shop-prod?", "These sessions go back to default:" with alias and role of each, or "No session uses it." If one is
  active: "The active one restarts." Buttons Cancel, Delete, as in 004.

Every button and field is a Tab stop; the names of the buttons say which profile they mean ("Rename shop-prod").

## Messages

| When | | Title | Text |
|---|---|---|---|
| stopped by another | information | Shop Production · ReadOnlyAccess stopped | Shop Production · AdministratorAccess has the same named profile, shop-prod. |

The message "the profile … is in use" of 004 goes; the question takes its place.
