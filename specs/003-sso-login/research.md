# Research: AWS Single Sign-On from the command line

Done on 2026-12-24. "Asked" means a request to the public sign-in endpoints in `us-east-1` with made-up input and
without an account.

## R1 · What AWS answers

| Request | Answer |
|---|---|
| Register `Paguri` with the scope `sso:account:access` and the grants device code and `refresh_token` | accepted; the registration lasts 90 days, its secret has 735 characters |
| Start a sign-in for a portal that does not exist, or a URL that is none | 400 `InvalidRequestException` |
| Token for an unknown device code, or a made-up refresh token | 400 `InvalidGrantException` |
| Accounts, keys or logout with a made-up token | 401 `UnauthorizedException` |
| A region that does not exist | no such host |

- **Decision**: `InvalidRequestException` when a sign-in starts means "no portal at this address".
- A region that does not exist looks like a missing network. When the first request finds no host, Paguri registers
  once more in `us-east-1`: if that works, the region is wrong. It is still a request to AWS and to nobody else.
- The [CreateToken page](https://docs.aws.amazon.com/singlesignon/latest/OIDCAPIReference/API_CreateToken.html)
  names the answers while waiting: `AuthorizationPendingException`, `SlowDownException`, `AccessDeniedException`,
  `ExpiredTokenException`. It does not say how much slower; RFC 8628 says 5 seconds, so that is used.

## R2 · Can this kind of sign-in be extended? (SC-004)

- The documentation does not say whether a sign-in with a code gives a refresh token ("if present").
- **Decision**: ask for the scope and the grant, use a refresh token when there is one, and report the end when
  there is none. Both ways are built and tested against the stand-in.
- **Open**: the answer with a real account. See `quickstart.md`; write it here.

## R3 · When to extend

- **Decision**: when something needs the token and it ends within 10 minutes or has ended. No timer.
- **Why**: the refresh token outlives the access token, so extending late works as well, and a computer that slept
  needs no special case.
- If extending fails for a reason that may pass and the token is still valid, the token is used.
- One at a time: several sessions renew in the same second, and a refresh token may work only once.

## R4 · The SDK

- `aws-sdk-sso` and `aws-sdk-ssooidc` without `aws-config`: nothing is read from the person's AWS files or variables.
- The SDK takes the proxy from `HTTPS_PROXY` and `NO_PROXY`, and repeats a request that was slowed down
  (`TooManyRequestsException`) with growing pauses. 8 tries instead of 3, because of hundreds of accounts.
- `SlowDownException` is not in its list; the wait for the sign-in handles it.
- Its `Debug` hides tokens. Error texts of AWS are never passed on, only the name of an unexpected error.
- **Stand-in**: the SDK lets the HTTP client be replaced. Tests answer there, without a socket. It is behind the
  Cargo feature `stand-in`, because `paguri_service` needs it for its tests as well.

## R5 · The keychain

- `keyring` 4.2 with `set_secret` (001). It blocks, and may ask the person to unlock: never on a Tokio thread.
- Windows takes 2,560 bytes an entry; a longer value goes into numbered entries. The first begins with their number.
- The entry is named after the integration's number. The start URL is kept inside and compared, so that a new
  workspace that gives the number again cannot send a token to another portal.

## R6 · The clock

- The end of a sign-in is counted from the moment it arrives, so a wrong clock does no harm.
- The end of the keys is a point in time from AWS. Keys that have just come and have already ended mean that the
  clock is ahead; the app says so. A clock that is behind cannot be seen here; AWS tools report it themselves.

## R7 · The developer command

- **Decision**: a Cargo example, `cargo run -p paguri_service --example sso`.
- **Why**: Cargo never puts an example into the program, so FR-010 holds without a switch, and the `paguri` binary
  can wait for the window (004).
- Its workspace is in `target/paguri-dev` and its keychain entries have a name of their own, so that it never
  meets the data of an installed Paguri.
