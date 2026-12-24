# Contract: chained sessions and IAM users in the window

Sizes, colors and labels: `../shoal-design` at `d9727a1`, `AddSession.html`, and `SessionActions.html` for the menu. Adds to
[012](../../012-iam-role-federated/contracts/window.md), which describes the form.

## The form

Access method is a list in Add: AWS IAM User, AWS IAM Role Chained, AWS IAM Role Federated (chosen at first). Not in Edit. Changing it keeps Named profile, Session Alias and Region, which come first in every kind.

| Field | | Said below it when wrong |
|---|---|---|
| **IAM Role Chained** | | |
| Role ARN | text | Role ARN is not valid. |
| Role Session Name | text, "Optional" | 2 to 64 letters, digits and _ + = , . @ - |
| Assumer Session | list with search: "Shop Production · ReadOnlyAccess" | Choose the session it starts from. |
| **IAM User** | | |
| Mfa Device | text, "Optional · ARN or serial number" | Mfa Device is not valid. |
| Access Key ID | hidden as it is typed | Access Key ID is not valid. / This key is a temporary one. Use a key that begins with AKIA. |
| Secret Access Key | hidden as it is typed | Secret Access Key is not valid. |

- In Edit both key fields are empty: "Leave empty to keep the saved keys". One filled and one empty is wrong.
- Without a possible assumer the list says "No session to start from". Two assumers with one name also show their account; IAM users with one name their region.
- An assumer that is gone is shown as nothing chosen.
- The hidden fields have no button to show them, and nothing can be copied from them.
- The form closes when the service has saved the session.

## Test credentials

At the right of the buttons, only in Edit. The result stands above the buttons until something is typed.

| | |
|---|---|
| while it runs | the button turns, the others work; Cancel ends the test |
| passed | Test passed. Credentials can be generated. None were saved. |
| IAM User with a device | Test passed. The access keys work. The MFA code is asked for when the session starts. |
| a login is needed | Log in first. Start Shop Production, then test again. |
| a code is needed | MFA code needed. Start CI User, then test again. |
| anything else | title and text of the message below |

## MFA code

Title "MFA code", "Insert the code from your device for CI User." One field with the focus, digits only, six at most. Buttons Confirm (from six digits on) and Cancel. `Enter` confirms, `Escape` cancels.

- While it is checked: Confirm turns, Cancel works.
- Refused: the field is empty again and has the focus. "MFA code is not valid. Wait for the next one." From the second time on also "Check the Mfa Device of the session."
- The dialog follows the snapshot. It also appears when a chained session starts from this user.

## Menu and deletion

- **Create Chained Session** after Change, not for a chained session. Opens the form with IAM Role Chained and the assumer filled in.
- **Edit Session**, menu and bar: for the three kinds made by hand.
- **Delete** of an assumer: "It stops if it is active. These sessions start from it and go too:" and the names; the list scrolls. The same for an integration.

## Messages

| When | Title | Text |
|---|---|---|
| the role refuses | Access denied | Shop Production may not assume this role. Its trust policy must allow it. |
| the same, assumer not an IAM User with a device | | and: A role that asks for an MFA code can only start from an IAM User with an MFA device. |
| the assumer is refused | Access denied | Shop Production is not allowed any more. Edit the session and choose another assumer. |
| its login lacks the role | Access denied | The login of Shop Production does not include its role. Start Shop Production to choose another. |
| access keys refused | AWS refused the access keys | Check them, and the clock of this computer. |
| no keys in the keychain | No access keys | Edit the session and fill in the access keys. |
| code needed; also a notification | CI User needs a new MFA code | CI User and Billing Audit work until 14:05. Button Enter code |

An assumer whose session is not there is named by its role and account.

## Table

Colors as in the samples of 004: IAM Role Chained purple `#c678dd`, IAM User orange `#d19a66`. Role: that of a chained session, empty for an IAM User.
