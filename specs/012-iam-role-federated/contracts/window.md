# Contract: federated sessions in the window

Sizes, colors and labels: `../shoal-design` at `d9727a1`, the screens named in the spec. Adds to
[005](../../005-integrations/contracts/window.md) and [006](../../006-named-profiles/contracts/window.md).

## From the person to the service

| Action | Where | Command |
|---|---|---|
| Add Session | + in the top bar | opens the form |
| Edit | menu of a federated session, the bar | opens the form, filled in |
| Create Session, Edit Session | the form | Add, Edit federated session |
| Continue, Show the window, Cancel | the waiting dialog | Continue login, Show the login window, Cancel login |
| Use this role | Choose another role | Use role |
| Log in | notification and message | Log in to address |
| add, edit, delete, log out | Options, IdP Url | the commands for addresses |

## The form

Title "Amazon AWS session" or "Edit session". Buttons Create Session or Edit Session, and Cancel.

| Field | | Said below it when wrong |
|---|---|---|
| Access method | fixed: AWS IAM Role Federated; not in Edit | |
| Named profile | list, "Add a new named profile" last | as in 006 |
| Session Alias | text | A session needs an alias |
| Region | list; the default region at first | |
| Role ARN | text | Role ARN is not valid. |
| SAML 2.0 Url | list, "Add a new identity provider url" last | The address must begin with https:// |
| Identity Provider | text | Identity Provider is not valid. / The role is in account 111122223333. Both must be in the same account. |

The accounts are compared as soon as both values are complete, everything else when the button is pressed. The first wrong field gets the focus. `Enter` and `Escape` as in 005.

At first the profile is `default`, as in Leapp. Without the AWS logo of the design beside the title: a title that is not plain text has no name for a screen reader. The form stays until the service has saved the session; what it refuses is said above the buttons.

In the messages below, the alias of the session stands before the title when it is about one.

## While the person logs in

"Finish the login in the browser window". "Sign in to your company there. The window then closes by itself. If it stays at the page of AWS, choose Continue." Buttons Continue, Show the window, Cancel.
**Differs from the design**, which has no Continue: the window may not notice the login (research R13). The dialog appears only when a browser window opens; until then the session is
pending as usual. Continue has the focus. After it the dialog is busy, with Cancel alone, and closes when Paguri has the login or gave up; the session is pending until it has keys.

## Choose another role

"Your login does not include the role Admin of this session. It includes:" and one line for each role with its account, one of them chosen. Buttons Use this role, Cancel. The list scrolls and works with
the arrow keys. A login without any role for AWS gives a message instead: "Your login includes no role in AWS. Ask your administrator".

## Options, IdP Url

Between General and Profiles; built like Profiles in 006.

- "Add a new identity provider url" with +. A wrong or used address is said below the field.
- One line each: the address, "Logged in · 1 session", "Logged out · 0 sessions". Log out (only when logged in), Edit, Delete.
- Delete asks. With sessions it refuses instead, "This address is needed", "Sessions use this address:", and names them.
- Log out with active sessions asks: "These sessions stop:".

## Messages

| When | Title | Text |
|---|---|---|
| no browser | No browser for the login | Install Chrome, Edge, Brave or Chromium. |
| AWS refuses | AWS refused the login | The identity provider or the role does not accept it. Check both with your administrator. |
| the response is too old | The login was too old | Check the clock of this computer, then start again. |
| Continue, but no response | The login did not finish | Start the session again and choose Continue when you see the page of AWS. If the page refused the browser, ask your administrator. |
| the folder is in use | The login window is still open | Close the browser window of the last login, then start again. |
| the region is not switched on | The region is off | This region is not switched on for the account. Choose another region. |
| the login has no role | No role for AWS | Your login includes no role in AWS. Ask your administrator. |
| login needed; also a notification | Your company wants you to log in again | Shop Production works until 14:05. Button Log in |

A browser that the page refuses says so in its own window. Paguri does not see it, and the text above is all it can add.

## Table

Color of the provider: cyan `#56b6c2`. The role is the last part of its ARN.
