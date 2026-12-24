# Contract: integrations in the window

Sizes, colors and labels: `../paguri-design` at `5d8fe10`, the screens named in the spec. Adds to
[004](../../004-main-window/contracts/window.md).

## From the person to the service

| Action | Where | Command |
|---|---|---|
| Add Integration | sidebar (line and +), first run | opens the form |
| Sync | top bar | Sync for each integration; disabled without one; turns while one is busy |
| Sync, Edit, Logout, Delete | menu of an integration | Sync; opens the form; Log out; Delete after a question |
| Log in | message, notification | Log in |

The menu opens with a right-click, a click, `Enter`, `Space`, the menu key or `Shift F10` on the line. Each line is a Tab
stop. While an integration is busy, Sync is disabled in its menu.

## The form

| Field | Rules |
|---|---|
| Integration type | AWS Single Sign-On; cannot be changed |
| Alias * | not empty |
| Portal Url * | `https://…`; what follows `#` and a last `/` are cut off |
| Aws Region | from the list, can be searched. "Where SSO is set up, not where you work." |

- Wrong input is shown under its field when Add integration is pressed, and goes when the field changes.
- While AWS is asked, the button is busy and the fields cannot be changed. "No portal at this address. Check the URL and
  the region." appears under Portal Url, every other failure above the buttons. What was typed stays.
- `Enter` in a field presses Add integration. Cancel, × and `Escape` close it and cancel the request.
- Edit is the same form with the title Edit Integration and the button Save; only Alias can be changed.

## The login window

There while the service has a code: spinner, code, Open the page again, Cancel. It takes the place of the form. The
browser opens by itself once. Cancel and `Escape` cancel the login. It closes by itself when the person has answered.

If the window of Paguri is not in front, it is not brought there: the browser has the attention of the person.

## Questions

Delete: "Delete Example Corp?" with "Its 5 sessions go too, and you are logged out." and Cancel, Delete, as for a session
in 004.

## Messages

As in 004, with the alias of the integration at the beginning.

| When | | Title | Text |
|---|---|---|---|
| login ends | warning, stays | login ends at 18:30 | 2 active sessions will stop. **Log in** |
| login ended | warning, stays | login ended | 2 sessions stopped. Start one to log in again. **Log in** |
| nobody answered | warning | login timed out | Sync the integration to try again. |
| denied in the browser | error | login was not allowed | You chose Deny on the AWS page. |
| no roles | information | no roles found | No account is assigned to you yet. Ask your AWS administrator. |
| sync: no network, or AWS is busy | error | no connection to AWS; AWS is busy | The sessions are as they were. Sync again. |
| logout: AWS could not be told | warning | logged out only here | AWS could not be reached. The login ends there by itself. |
| keychain | error | system vault is locked | Unlock the keychain, then try again. |
| anything else | error | something went wrong | the sentence of the error |

- One session is "1 session".
- A message about an integration replaces the older one about it. A login that works takes it away.
- 004 showed "login ended" for a session that starts. That case now logs in and has no message.

## System notifications

"Login ends" and "login ended", at the same moments as the messages; one for each integration at a time.

| | Title | Text | Buttons |
|---|---|---|---|
| ends | Example Corp: login ends at 18:30 | 2 active sessions will stop. | Log in, Later |
| ended | Example Corp: login ended | Shop Production and Shop Staging stopped. More than three: "5 sessions stopped." | Log in |

A click on the text brings the window to the front. Log in does that too, and logs in. Later does nothing.
