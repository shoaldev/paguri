# Contract: the service

Adds to [002](../../002-aws-files/contracts/service.md) and [005](../../005-integrations/contracts/service.md).

## Commands

| Command | Does |
|---|---|
| Use profile (session, name). **New** | adds the name if needed, gives it to the session, restarts the session if it runs |
| Set default region (region). **New** | for sessions that are added later |
| Change session | as before; the window uses it for the region |
| Add, rename, delete profile | as before |
| Start (session, agreement) | as before; the agreement comes from the question |

- A change that fails gives one Failed about nothing in particular, and stops nothing.
- Use profile with the profile the session has, or Change session without a difference in profile or region, restarts nothing.

## Events that the window shows from now on

| Event | With |
|---|---|
| Ask to replace | session, profile, and for each file its path and where the copy goes; the agreement |
| Stopped by another | the one that stopped, the one that took over, the profile |

The snapshot has the profiles and the default region since 002.
