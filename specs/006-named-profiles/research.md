# Research: Named profiles and Options

Leapp's documentation was read on 2026-12-24:
[Named Profiles](https://docs.leapp.cloud/latest/built-in-features/aws-named-profiles/),
[General options](https://docs.leapp.cloud/latest/built-in-features/general-options/),
[Edit session](https://docs.leapp.cloud/latest/edit-session/).

## R1 · What is there already

| Needed | Since |
|---|---|
| add, rename, delete a profile; sessions follow or go to `default`; a restart if they run | 002 |
| one active session for each profile; the old one stops after the new one has its keys | 002 |
| the question with the files, their copies and the agreement; `StoppedByAnother` | 002, shown by nobody yet |
| change the region of a session | 002, "change session" |
| the default region of new sessions | read since 002, cannot be set |
| what a logout remembers follows a renamed or deleted profile | 005 |

**Missing in the service**: a new name for a session in one step (R3), and setting the default region.

## R2 · An active session whose profile or region changes

- **Decision**: it stops, its entry goes, and it starts again, as 002 (FR-004) says.
- **Why**: Leapp's pages disagree: one says it stops and has to be started by hand, the other that it restarts. The design
  says "An active session restarts with the new profile."
- If the start then needs an answer (a foreign entry) or fails, the session is inactive, with the question or a message.
- If another session is active with the new profile, that one stops when the keys are there, with the message of R7. This
  also happens when a profile is deleted and `default` is in use.
- **Alternative**: keep the old keys and only write them under the new name. Faster, but a second way to start; not needed.

## R3 · A new name while changing the profile

- **Decision**: a command "use profile (session, name)" that adds the name if it is new, saved together.
- **Why**: two commands could leave a profile that nobody asked for if the second fails.
- **In the window**: the list of the design, that can be searched, with "Add a new named profile" always last, also while
  searching. Choosing it puts an empty text field in place of the list. The rules of `ProfileName` are checked when Change
  is pressed. A name that exists is simply used.
- **How**: `Select` with its own list, whose last item matches every search. It is an ordinary row, so it works with the arrow
  keys; the line above it in the design is left out. The footer
  of `Combobox` would need its own way for the keyboard.

## R4 · Names that differ only in case

- **Decision**: they are two profiles, without a warning.
- **Why**: AWS tools tell them apart (002, R1), and a team may have both. The search in the list ignores case, so the other
  one is seen before a new one is typed.

## R5 · What General shows

- **Decision**: Default Region as a list. Method and Color as fixed lines, because each has one value until 009 or a second
  theme. **Session duration comes with 010**, which opens the web console.
- **Why**: decided by the user on 2026-12-24; the specs of 006 and 010 say so. A choice without an effect would mislead. Leapp allows 1 to 12 hours; the design shows 1 hour.
- A changed method while sessions are active is 009's (its story 1, scenario 3).

## R6 · Default region

- **Decision**: only for sessions that are added later, by a sync too. Existing ones stay.
- **Why**: "for every new session" in Leapp's documentation. It does not say what happens to existing ones; changing them
  would restart active sessions by surprise.
- A region that the account does not allow cannot be known before a tool uses it. Change, Region corrects it.
- The integration form also starts with it, as since 005.

## R7 · Which session stopped

- **Decision**: title "Shop Production · ReadOnlyAccess stopped", text "Shop Production · AdministratorAccess has the same
  named profile, shop-prod.", information, leaves by itself.
- **Why**: the design says "It has the same named profile", but FR-006 asks for both names. Role and alias together, since
  sessions of one account have the same alias. A session without a role shows its alias only.

## R8 · The Replace question

- **Decision**: a dialog of its own, in place of the message of 004 (R7). Replace sends the start again with the agreement of
  the question. Cancel does nothing: the session is inactive already, and one that was active with this name still is.
- It says which files, and for each where its copy goes. For the config file it says that only the role and Single Sign-On lines go
  (002, R2). A path in the home folder begins with `~`, as in the design.
- The focus is on Cancel, as for Delete in 004: `Enter` by accident replaces nothing.
- "Asked once for each name" needs nothing more: after a stop the entry is gone, so there is nothing foreign left.
- A second question about the same session replaces the first. Questions about other sessions lie on it.

## R9 · Options

- **Decision**: a dialog of the design with tabs; every change applies at once, and Done, `Escape` and × close it. There is no Cancel, so
  nothing waits for Done.
- **Rename** as in Leapp: the pencil puts the name into the field at the top, + becomes a check mark. `Escape` there goes back to
  adding, and only a second one closes Options.
- **Delete** always asks, and names every session with its role, in a list that scrolls. Without sessions it says "No session uses it."
- The dialog of `gpui-kit` takes its name for screen readers only from a plain title (005). The design has none, so **decision**: the
  plain title "Options" stays above the tabs, a difference from the design that costs one line.
- **Tabs**: our own two buttons with the role of a tab, since those of `gpui-kit` have the icon beside the text, not above it.

## R10 · Containers

- The credentials file is replaced, not rewritten (002, R4). A container has to mount the **folder** `~/.aws`; a file mounted alone
  would keep the old content. SC-001 says folder; the quickstart shows it.
- The file is readable only by its owner. On Linux a container that runs as another user cannot read it; it has to run with the
  person's id.
