# Research: IAM Role Federated

Read and tried on 2026-12-24, on macOS (arm64) with Chrome 159. What was tried is in [spike/results.md](./spike/results.md).

## R1 · How the login response is taken from the browser

The page of the company ends by sending a form to the SAML address of AWS. Three ways were tried, with a page of our own and with Google:

| | A: DevTools over a pipe, for the window too | C: the browser takes a TLS listener of Paguri for AWS | **E: an ordinary window, then A without a window** |
|---|---|---|---|
| Google | **refuses**: "This browser or app may not be secure" | accepts | accepts, and is still signed in without a window |
| What the person sees | an ordinary window | Chrome's bar about an unsupported flag | an ordinary window |
| An HTTP proxy | works | **does not work: the response goes on to AWS** | should work; not tried |
| When the login is done | known | known | **the person chooses Continue** |
| Control by other programs (FR-006) | none | none | none |

- **Decision**: E, on 2026-12-24.
  1. The window: the browser with its own profile folder `--app=<address>` and `--window-size=500,700`: small, without tabs and address bar, as Leapp's (asked for by the user). Paguri has no connection to it.
  2. Continue: Paguri ends that browser, starts it again without a window (R3) with `--remote-debugging-pipe`, asks it to hold every request to the SAML address of AWS, takes
     the response from the first one and drops the request.
- **Why**: the only way without a warning and without a refusal. Each start after the first, and each renewal, is step 2 alone.
- **Price**: one more click whenever the company wants a login. The window ends at a page of AWS, because the first response goes there as in any browser;
  Paguri does not use that one. A web console login may stay in the profile; logging out of the address deletes it.
- **FR-005**: in step 2 Paguri attaches to no page and asks only for requests to that address.
- **Not to be done**: hiding `navigator.webdriver` or the bar of C with a switch.
- **Alternatives**: a debugging port with a number (every program can connect, FR-006); an extension in the person's own browser (one more thing to install, a shop to
  publish in, and not a profile of Paguri's own); a web view (gpui-kit has none); a Chromium inside the app, as Leapp has with Electron (very large).
- The person's own, running browser cannot be used: switches only count when it starts, and Chrome refuses the pipe for its default profile.

## R2 · Closing the window, and ending the browser

- **Closed by the person**: on Windows and Linux the process ends, on macOS it stays (Linux and Windows not tried). When it ends, Paguri does what Continue does: the person may have been done.
  Without a response the start ends, without an error. On macOS the dialog waits for Continue or Cancel.
- **Continue without a login**: nothing comes within 30 seconds; a message says so.
- **Ending it**: politely, or cookies that were not written yet are lost. `kill -TERM` on macOS and Linux (tried on macOS), `taskkill` without `/F` on Windows (not tried); by force only after ten seconds.
  `Child::kill` of the standard library is the forced one.
- **Show the window**: the browser is started again with the same folder; it hands over to the running one, which opens the address in a new window in front.
- **Paguri ends by a crash**: the window stays and holds the folder. A start without a window then ends at once without a response; the message says to close the login window first.

## R3 · Renewal without a window

- **Decision**: the same browser profile, started with `--headless=new --restore-last-session`, the response taken as in R1, then the browser ends. Google was still signed in this way, 2 of 2; **a real SAML app has not been tried**.
- **Why**: worked every time here, in 0.3 s with a local page. It is the browser's own mode without a window, and it says so in its User-Agent
  ("HeadlessChrome"). That is honest, and a page may refuse it; then the person is asked (R6).
- `--restore-last-session` keeps cookies that end with the browser. Without it such a login is lost at once, and an hourly window would follow (SC-002).
- **Alternatives**: a hidden page (`hidden: true`) failed 3 times out of 5; a browser that keeps running took about 860 MB; a minimized window is a window.

## R4 · One browser profile for each address

- **Decision**: a folder `saml/<number of the address>` beside `workspace.json`, readable only by the user. Logging out ends the browser and deletes the folder.
- **Why**: FR-013 without touching a cookie, and an address cannot use the login of another one.
- **Price**: about 14 MB each, and two addresses of one company need two logins.
- The folder belongs to one browser. If the person removes that browser and another is used, the folder is made anew and they log in again. The name of the browser is a file in it.
- Only one browser can use a folder at a time, so logins and renewals of one address wait for each other.
- **Alternative**: one folder for all. Logging out of one address would mean finding its cookies.

## R5 · Which browser, and how it is started

- **Decision**: the default browser if it is Chrome, Edge, Brave or Chromium, else the first of them that is found, in this order.
- Default: macOS `defaults read com.apple.LaunchServices/com.apple.launchservices.secure`, Windows `reg query` for `UrlAssociations\https\UserChoice`,
  Linux `xdg-settings get default-web-browser`. An answer that is not understood is no default; then the usual places are searched.
- The pipe needs two extra handles in the browser. On macOS and Linux a `/bin/sh` puts them in place, without `unsafe`. On Windows
  `--remote-debugging-io-pipes` takes the numbers of two inheritable handles, from `interprocess`, which the architecture names already.
  Its pipes are inheritable at both ends: Paguri's own ends must be copied with `try_clone` and the first ones closed, or the browser would not notice that Paguri has ended. **Not tried on Windows.**
- No library for DevTools: it is six messages. The known ones start the browser with switches for automated tests and listen on a port.
- Switches: the folder, no first-run page, no question about the default browser, and those of R1 and R3. No others.

## R6 · When the person is asked

The pages are not read (FR-005), so "wants the person" cannot be told from "cannot be reached".

| | What happens |
|---|---|
| Start, never logged in or logged out | the window; after Continue, without a window for 30 seconds |
| Start, logged in before | without a window for 15 seconds, then the window |
| Renewal | without a window, 15 seconds. A failure is tried again with the pauses of 002. **After the second in a row** a notification says so and offers Log in; the keys still work until their end |
| Several sessions with one address | one login. Its response serves the session that waited first; the others then ask without a window (R7) |
| Another one fails right after a login | a message, not a second window (FR-011) |

- **Alternative**: open the window at once and hope the page passes. It flashes at each start (story 2, scenario 2).

## R7 · One response, used once

- AWS does not say whether a response may be used twice. FR-014 says once, and one more request without a window is cheap.
- The choice of another role (FR-009) does not keep the response either: a choice can take longer than the few minutes it is valid. The session is saved with the new role and started again, normally without a window.

## R8 · What is read from the response, and what AWS checks

- Form field `SAMLResponse`, base64, XML. Read from it: the attribute `https://aws.amazon.com/SAML/Attributes/Role`, whose values are role and
  provider with a comma between, in either order. Nothing else.
- Paguri does not check the signature. AWS does; the list of roles only decides what is offered.
- An encrypted response, or one without the attribute, has no roles that can be read. Then AWS is simply asked with the role of the session.
- **Libraries**: `roxmltree` 0.21, `base64` 0.22, `form_urlencoded` 1. All three are in `Cargo.lock` already. `roxmltree` refuses a DTD unless told otherwise,
  so no entities. XML by hand would be the wrong place to save.
- Addresses: `https://signin.aws.amazon.com/saml…` and `https://<region>.signin.aws.amazon.com/saml…`. China and GovCloud are out of scope.

## R9 · The keys

- **Decision**: [`AssumeRoleWithSAML`](https://docs.aws.amazon.com/STS/latest/APIReference/API_AssumeRoleWithSAML.html) with `aws-sdk-sts` 1.135, one hour, in the region of the session, without credentials.
- Each role allows at least one hour. Keys can still end sooner, when the response carries `SessionNotOnOrAfter`; the end that AWS answers counts.

| AWS says | Sentence |
|---|---|
| `IDPRejectedClaim`, `AccessDenied` | AWS refused the login. The identity provider or the role does not accept it. Check both with your administrator |
| `InvalidIdentityToken` | the same |
| `ExpiredTokenException` | The login was too old when AWS got it. Check the clock of this computer |
| `RegionDisabledException` | This region is not switched on for the account. Choose another region |

- `ExpiredTokenException` means "sign in again" for Single Sign-On (003). The STS call therefore has its own mapping.

## R10 · The form

- **Decision**: one form, new here, for Add and Edit. 007 adds its two access methods. Until then the access method is a fixed line, as 006 did with a choice of one value.
- Named profile and SAML 2.0 Url are lists with "Add a new …" last, as in 006 (its R3).
- Create Session saves the address, the profile and the session in one change, and does not start it.
- Role and provider: `arn:aws:iam::<12 digits>:role/…` and `arn:aws:iam::<12 digits>:saml-provider/…`. A space around a pasted value is dropped.
- A changed role, provider, address, profile or region restarts an active session, as in 006. A changed alias does not.
- Test credentials, which the design shows in Edit Session, is 007's.

## R11 · The address in the workspace

- `workspace.json` gets a list of addresses: number, address, whether a login worked last. No secret. The version stays 1: nothing is released, and a file without the list is read as an empty one.
- **Why the state is saved**: the folder alone does not say it; a login that was cancelled leaves one too.
- An edited address loses its login, because it may be another company's; its active sessions restart.
- An address that sessions use cannot be deleted (story 5). One that nobody uses stays until it is deleted.

## R12 · What 003 to 006 built meanwhile

The spec was written for an order in which 012 came first. Built since and used here: the Replace question (006, so FR-015 is done), Options with
its tabs (006), the queue of logins and sessions that wait for one (005), the login window (005), notifications (005).

## R13 · The window closes by itself

Asked for after the first login with a real SAML app: the window stayed at the page of AWS where one chooses an account, which Paguri does not need.

- **Decision**, 2026-12-24: the window gets `--proxy-pac-url` with a rule of one line: the sign-in of AWS (`signin.aws.amazon.com` and its regions) goes through a port of Paguri
  on this computer, everything else directly. Paguri carries the encrypted bytes and cannot read them. More than 6 KiB sent in one connection is a login:
  the window closes, and it goes on as after Continue (R1). What came last is kept back, so AWS does not get that login whole.
- **Tried** on macOS with Chrome 159 and a page of our own: a connection opened in advance sent 2,041 bytes, one with a small login 6,976. The window closed within a second of the login, not
  before. The switch is not among those for which Chromium shows a warning bar (`bad_flags_prompt.cc`, read the same day); `--host-resolver-rules`, the shorter way, is.
- **With a real SAML app** and the login of Google, by the user on macOS: accepted, and the window closed. **Not tried**: other pages, Windows, Linux.
- **A proxy of the system**: the switch would take its place, so then it is not given and the person chooses Continue. Asked: `scutil --proxy`, `reg query` of the Internet Settings,
  on Linux the usual variables and `gsettings`. Not noticed: automatic detection on Windows, the settings of KDE.
- **A mistake** (a login page that is itself at the sign-in of AWS and sends a lot): the message that the login did not finish, and the next window of this address waits for Continue.
- **Other programs** on this computer can reach the port while the window is open. They get only to the sign-in of AWS, and can at worst close the window; they do not control the browser (FR-006).
- **Alternatives**: reading the history or the cookies of the profile (against FR-005), the title of the window (needs a permission on macOS), DevTools (Google refuses, R1).
