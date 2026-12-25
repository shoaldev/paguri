# Research: Session tools

Read on 2026-12-25: [custom console access](https://docs.aws.amazon.com/IAM/latest/UserGuide/id_roles_providers_enable-console-custom-url.html)
of AWS, and the sources of the crates in `Cargo.lock`. Nothing was tried against AWS; what is only read is in the table "First" of the quickstart.

## R1. How the console opens

**Decision**: `getSigninToken` with the keys of the session at `https://signin.aws.amazon.com/federation`, then an address with `Action=login`, that token, and
`https://console.aws.amazon.com/console/home?region=…` as destination. The keys go in the body of a `POST`, not in an address.

**Why**: the only documented way. The default host works for every region; one host is less to get wrong. The page says that `POST` is supported and has an example, but one of its notes speaks of `GET` only: to be tried.

**Instead**: a host for each region (no gain for a person, and a list to keep); `GET` (keys in an address, which proxies log).

## R2. How long it lasts

**Decision**: `SessionDuration` from Options, except for a chained session. When AWS refuses the request (4xx) it is asked once more without the length; the console then lasts as long as the keys.

**Why**: AWS fails the request when the length is not below the maximum of the role, and that maximum is one hour unless somebody changed it. Paguri cannot read it. AWS does not document the name of the error, so none is looked for.

## R3. Which keys

**Decision**: those of the active session if they work for 30 minutes or more; else new ones from the same source as a start. New ones are used once and dropped: the session stays as it was.

**Why**: the second is quick for Single Sign-On, but starts a browser for a company page (SC-001). Below 30 minutes a console without a length of its own would end too soon.

A login or a code that is missing is asked for as at a start, and the console opens after it. When the login of a company does not include the role, it is an error: choosing another role would start the session.

## R4. Sending the request

**Decision**: the connector that the SDK uses, `aws_smithy_http_client::Connector`, called directly and told to read the proxy from the environment, which its `default_connector` does not. `aws-smithy-runtime-api` and `aws-smithy-types` are no longer only for tests.

**Why**: the address is not one of an SDK. The crate is compiled already, and the stand-in for AWS takes its place in tests. `reqwest` would be a second stack for the same.

## R5. Who opens and copies

**Decision**: the service sends the address in an event, as a type that `Debug` does not print. `Background` gives it to the system at once and keeps nothing. This touches principle I; see Complexity Tracking of `plan.md`.

**Instead**: `open` and a clipboard crate in the service: two dependencies for what GPUI does.

## R6. The role ARN of a Single Sign-On session

**Decision**: the entry is not shown. The real ARN has a suffix that only AWS knows (`AWSReservedSSO_…_<hash>`), and one put together from account and role would be wrong where it is pasted (FR-003).

## R7. Filters and segments

**Decision**: a value or more for each of provider, profile, region and integration; one of the values must fit, and every kind that has any. Segments are in `workspace.json`, by name; saving with the same name replaces, which is how one is changed. The search is not part of a segment.
A renamed profile is renamed in segments. A deleted profile or integration stays in them: without it the segment could show every session. The list of the filter shows it, so that it can be turned off.

## R8. Clicks and columns

- The table does not tell of a click with Ctrl or Command: the row listens itself. On macOS Ctrl and click stays the right click.
- Hidden columns and whether the segments are unfolded are in `window.json`, beside the sidebar.
- A menu of the component closes with a choice; turning off two columns takes two visits.
