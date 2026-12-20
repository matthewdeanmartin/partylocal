# Party operational failures

Open `/service-status` from Party's navigation or red banner. It reads the public `/.well-known/ops/health` contract. A failed refresh keeps the last successful details but labels them stale. If the board is down before any HTML loads, the browser's own connection error is unavoidable; an external SRE probe is required to detect that case.

## Runbooks

| Check / runbook | What to inspect |
| --- | --- |
| `delivery.mail`, `delivery.mastodon`, `delivery.dropped` / `party-delivery` | Admin → Channels: failed jobs, blocked channel, credential validation and delivery budget. Verify the bot's actual handle and account-link eligibility. Fix the cause before retrying a retained job. Retry can send a real message. Historical failed jobs keep the flag red until resolved. |
| `bot.poll` / `party-delivery` | Commands must be enabled intentionally. Inspect the bot's validation and last polling error in Channels. Success clears the stored poll error. |
| `publication.last` / `party-publication` | Inspect publication settings, authorization and last error. A successful publication clears the failure; an overdue check can mean worker starvation. |
| `worker.progress` / `party-worker` | Check the board log and sysinfo for blocked outbound work. Heartbeat uses monotonic time, not the wall clock. No restart is automatic. |
| `probe.latency` / `network` | SRE measures DNS/connect/TLS/response transfer. Five seconds warns; fifteen seconds fails. Compare network signal and load before blaming app execution time. Each successful fast probe clears its latency finding. |
| SRE `down` | Check board power, LAN, DNS and trust from the SRE host. The board cannot report its own total outage. |

A configured channel that is not ready is a failure. Queues warn at ten minutes and fail at thirty. Intentionally unconfigured channels with no queued work are healthy. Historical drop counts remain a warning; they are not proof of a current outage.

## Activating external monitoring

In Mastomini bots' SRE settings, verify all of these on the live instance:

1. SRE is enabled and Boards includes `https://party.local` without removing other targets.
2. Schedule is every five minutes (or another explicitly chosen interval). Existing saved settings override the new defaults.
3. At least one independent alert route is configured: ntfy or email. A Mastodon DM alone cannot cover a Mastodon outage. Keep routine all-clear posts disabled for frequent probing.
4. Rules `down` and `check.fail` retain notify or issue behavior. Rule overrides can deliberately suppress alerts.
5. With owner authorization, run a channel test and observe actual receipt. Tests against scripted HTTP prove ordering and deduplication, not delivery to a real device.

Party and SRE firmware are separate deployments. Updating Party alone provides the banner and health checks, but does not change the running bot's code or saved configuration. Neither source changes nor a passing health response establish that independent alerts are enabled.

## HTTP and startup

The production Club House HTML upgrades plain HTTP browser entry at `party.local` to HTTPS, preserving deep links, query strings and fragments. `/trust` and `/ca` remain available from the framework over HTTP. Install the existing household CA when needed; never create a replacement CA. A browser certificate-error page cannot be repaired by app JavaScript.

Unknown routes show a missing-page explanation. Session-load errors and lazy-page failures offer recovery instead of silently redirecting to an empty or signed-out page. Reload is read-only; forms are never automatically resubmitted.

## Retrying long Mastodon messages

Delivery uses a responsive two-column grid: Retry actions on the left, status,
recipient/subject and wrapping error text on the right. A retry disables its
button until the request finishes. Retrying sends that retained delivery; saving
credentials only verifies the account identity and does not replay failed jobs.

The worker reads `/api/v2/instance` (v1 fallback on 404) for the posting limit and
URL allowance. It freezes a thread plan before posting and sends one part per
worker step. Each continuation replies to the preceding remote status ID. Direct
messages repeat the recipient mention and direct visibility on every part.
Plain text is counted conservatively by Unicode scalar, URLs stay intact, and
whitespace is normalized at word boundaries. There is no 480-character truncation.

Part index, preceding status ID, target bot identity and the plan survive restart
and manual retry. Each part has its own stable idempotency key. This prevents
reposting accepted parts during ordinary retry/restart recovery; remote-server
idempotency retention still bounds protection if a response/commit is lost for
longer than that retention window. A changed bot account cannot continue an old
thread. Access and notification preferences are rechecked before each part.
Completed or suppressed jobs discard their message text and saved parts.

Unknown/invalid server limits fail visibly rather than guessing. Existing failed
jobs are not retried automatically by this update. No live test messages were
sent as part of verification. Tests cover a 140-character server, full long text,
Unicode, URLs, direct-message prefixes, and failure/reboot/manual-retry midway
through a thread.
