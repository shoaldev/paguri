# Research: IAM Role Chained and IAM User

Read on 2026-12-24: the documentation of AWS and Leapp, the source of `aws-sdk-sts` 1.135, and what 002 to 012 built. **Nothing was tried with AWS yet.**

## R1 · The two calls

| | IAM User | IAM Role Chained |
|---|---|---|
| Call | [`GetSessionToken`](https://docs.aws.amazon.com/STS/latest/APIReference/API_GetSessionToken.html) | [`AssumeRole`](https://docs.aws.amazon.com/STS/latest/APIReference/API_AssumeRole.html) |
| Signed with | the access keys | the temporary keys of the assumer |
| Time | 12 hours; AWS allows 15 minutes to 36 hours | 1 hour, the most for a role assumed from a role |
| Region | that of the session | that of the chained session |

- **Decision**: both with `aws-sdk-sts`, the credentials given to the one request. The client keeps none, and nothing is read from the person's files.
- A user without a device also gets temporary keys. The access keys themselves are never written to the AWS files.
- Keys of `GetSessionToken` may call `AssumeRole`. Without a code they may not call IAM; the person sees that in their tool, not here.
- One hour also when the assumer is an IAM User, where a role may allow more: one rule, and every role allows one hour.
- **Alternative**: assume the role with the access keys and a code directly. Then each role would ask for a code of its own.

## R2 · Who the assumer is

- **Decision**: an assumer is either a role of an integration (integration, account, role) or a session made by hand (its number).
- **Why**: a logout removes the sessions of an integration and the next sync makes them anew with other numbers (005). With a number alone, every logout would break the chained sessions. This way they come
  back to life by themselves, and a chained session can start right after a logout: the login comes first, as story 1 wants.
- A role that a sync removed: the chained session stays. Its start fails with "The session it starts from is not allowed any more", and Edit offers another.
- Possible assumers: every session that is not chained itself.
- **Alternatives**: keep the old numbers in what a logout remembers (still lost when a role goes and comes back); copy the assumer into the chained session (an edit would not follow).

## R3 · What AWS refuses

| | Seen as | Sentence |
|---|---|---|
| Wrong code, or a code used before | access denied, while a code was sent | The code is not valid. Wait for the next one |
| Wrong device | the same; AWS does not tell them apart by name | the sentence above also names the device after the second refusal |
| Wrong access keys, or a wrong clock | `InvalidClientTokenId`, `SignatureDoesNotMatch` | AWS does not accept the access keys. Check them, and the clock of this computer |
| The role does not trust the assumer | access denied on `AssumeRole` | see R6 |
| Region | `RegionDisabledException` | as in 012 |

- The documentation says only "access denied error" for a wrong code. The names in the third line are from general knowledge of AWS. **Both are to be tried with the personal account first.**
- No text of AWS is kept, as in 003.

## R4 · What is in the keychain

- **Decision**: one entry `session-<number>`: access key ID, secret, and, once a code was accepted, the device and the keys obtained with it.
- **Why one**: new access keys or another device make the kept keys worthless; one write replaces all. The keychain layer splits long values on Windows already.
- The access key ID is there too, because FR-004 says access keys, not only the secret. So the form cannot show it: in Edit both fields are empty and say "Leave empty to keep the saved keys".
- **Order**: Create saves the session, then the keychain. If the keychain refuses, the session is taken away again and the form says why. Delete removes the entry first; if that fails, the session stays.
  So a crash can leave a session without keys, which says "Edit it and fill in the access keys", but never a secret that nobody knows of.
- Calls to the keychain block and go one after the other, as in 003. The helper for that moves from `sso.rs` to `keychain.rs`.

## R5 · When the code is asked for

| | What happens |
|---|---|
| Start, kept keys last more than 15 minutes | no code, also after a restart of the app |
| Start, otherwise | the dialog; all sessions that need this user wait for the one code |
| Wrong code | the dialog stays and says so |
| Cancel | those sessions are inactive, without a message |
| Renewal, ten minutes before the end | **no dialog**. A message and a notification with Enter code, once. The keys work until their end, then the session stops |

- **Why 15 minutes**: a session renews ten minutes before the end of its keys (002). Keys given out later than that would ask for a code at once.
- **How**: "needs a code" goes the way of "not signed in". 005 and 012 have a place where sessions wait: an integration, an address. An IAM User with a device becomes the third.
- Two users that need a code at once: one dialog after the other.
- Kept keys are given only while the device in the workspace is the one they were made with.
- **Security keys** (FIDO) give no six digits and AWS does not take them for these calls. The device field refuses their ARN.

## R6 · A chain

- **Decision**: the source of keys asks itself for the keys of the assumer, then assumes the role. The assumer's state, profile and entry in the AWS files are not touched.
- The place where a chained session waits is that of its assumer. So start, renewal, the end of a login and logout treat it like one more session of the integration or address: it stops when the
  person logs out, because its next renewal could not work.
- After a login with SAML the response serves the session that waited first (012, R7). If that is a chained one, the keys go on into the chain.
- A federated assumer whose login lacks the role: the message names the assumer and says to start it, which opens "Choose another role". The choice is not offered for the chained session,
  as it would change another session.
- Access denied is said of the assumer or of the role, depending on which step failed. For the role: "Shop Production may not assume this role. Its trust policy must allow it." AWS does not say
  whether MFA was the reason, so, unless the assumer is an IAM User with a device: "A role that asks for an MFA code can only start from an IAM User with an MFA device."
- That the code of `GetSessionToken` satisfies such a role is not said outright by the documentation; **to be tried**.
- Keys of the assumer are not remembered between starts. One call more, and nothing that can be out of date.

## R7 · Role Session Name

- 2 to 64 letters, digits and `_ + = , . @ -`. Checked in the form.
- **Decision**: empty stays empty in the workspace; at each start it becomes `paguri-<user>`, with `-` for what AWS does not accept, cut at 64. The user is from `USER`, on Windows `USERNAME`; without one it is `paguri`.
- **Alternative**: fill it in when saving. It would go along when a workspace is copied to another computer.

## R8 · Test credentials

- **Decision**: only in Edit Session, as in the design, for every kind in the form. It uses what is typed, not what is saved.
- It opens no login and no code dialog: it says "Log in first" or "Start CI User first" instead. A test is a question, and a login has consequences of its own.
- **IAM User with a device**: the access keys are tried without a code, and the result says that the code comes at the start. A code is accepted once, so a test with one would make the person wait for the next before the start.
- A new user is tested by creating and editing it. **Alternative**: the button in Add too; the design has none there.

## R9 · Differences from the design

| | Why |
|---|---|
| A wrong code is said in the dialog, which stays; the design shows a message, "Start the session again" | the spec: "says so and asks again" |
| Create Session can be pressed with empty fields and names them | as the form of 012 does already |

## R10 · One form, one set of commands

- **Decision**: a `Draft` holds what is filled in for any of the three kinds, without secrets; access keys travel beside it. Add and Edit replace the two commands for federated sessions.
- The form closes on an event "Saved" instead of comparing the snapshot with what was sent: whether the keychain took the keys cannot be seen in a snapshot.
- The access method is a list in Add, in the order of the design. AWS IAM Role Federated stays the first choice, since the first users need it. Changing it keeps profile, alias and region.
- The version of `workspace.json` stays 1: nothing is released, and no app could make these kinds.
