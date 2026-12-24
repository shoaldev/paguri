# Results of the spike

2026-12-24, macOS (arm64), Chrome 159.0.8154.113, new browser profiles, a login page of our own. No real account but for the table at the end, nothing sent to AWS.
`python3 login.py check` repeats the first three lines.

| Tried | Result |
|---|---|
| A, with a window and without | response taken before it left, 0.4 s; `navigator.webdriver` true |
| C, with a window and without | response taken, `navigator.webdriver` false; a bar about an unsupported flag |
| Cookies that end with the browser, then without a window | kept with `--restore-last-session` (3 of 3), lost without |
| A response of 26,668 characters over the pipe | complete |
| A: the person closes the window | an event at once |
| A: Paguri ends | the browser ends |
| C with an HTTP proxy | **fails**: the request for the host of AWS goes to the proxy, with `--host-rules` too |
| C: the person closes the window on macOS | not noticed; the process stays |
| `--headless=new` with a saved login | 5 of 5 |
| Hidden page in place of headless | 2 of 5 |
| A browser that keeps running | about 860 MB |
| Two browsers with one profile folder | the second one exits |
| E: `--app` with `--window-size=500,700` | 500 × 700, also with a folder that was used before; 668 high inside. With the flag of C it is 612: the bar is not there in E |
| E: started again while the window is open | the second process ends with 0, a second small window opens |

## Not tried

| | |
|---|---|
| A renewal at Google without a window | needs a SAML app of one's own: `python3 login.py plain https://…` |
| Windows, Linux; Edge, Brave, Chromium; E behind a proxy | |

| Page | Way | Login with second factor | Renewal without a window | Date |
|---|---|---|---|---|
| Google, personal account | A | **refused**: "This browser or app may not be secure" | – | 2026-12-24 |
| Google, personal account | **E**: an ordinary window, then A without a window | signed in; the warning bar and the second factor not noted | still signed in, 2 of 2 (looked at myaccount.google.com, no SAML) | 2026-12-24 |
| Google, personal account | C | signed in, with Chrome's warning bar; second factor not noted | – | 2026-12-24 |
| A SAML app of the user with the login of Google, in Paguri itself | **E**, the window closing by itself (R13) | logged in with a second factor; the window closed; a warning bar not noted | the response after the login came without a window; a renewal not noted | 2026-12-24 |
| Google Workspace of one's own | | | | |
| Keycloak | | | | |

**Chosen: E** (research R1).
