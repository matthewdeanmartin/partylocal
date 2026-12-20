# Party.local bug sprints — October 31, 2026

Code-investigated backlog; sprint numbers continue the original 0–13 plan.
Existing uncommitted work is preserved. Sprint 14-15 firmware was written and hash-verified on October 31; post-boot verification is recorded in DEPLOY.md.

## Sprint 14–15 implementation, October 31

Implemented and tested locally:

- B1: linking progress, duplicate-click guard, nearby errors, OAuth stage logging, and callback failures routed to the unguarded finishing page. Previously a signed-in user could be redirected away from `/signin?error=...` before seeing the failure. Browser regression covers this.
- B2: shared API start/success/failure logs with request IDs and timing, OAuth failure logs, backend action/request/queue/worker outcome logs. PINs, query strings, message bodies and provider response bodies are excluded from new logs. Required overview, notices, people, household, session and sign-out failures no longer silently become success/empty lists in the changed paths. Shared private-section loads only suppress explicit 403/404 permission denials; network/server failures propagate.
- B3: desktop and mobile plans distinguish loading, empty success and failure, with retry. Browser regression delays and fails the overview request.
- B4: correct per-channel queue-drop accounting; mail's daily cap cannot block Mastodon jobs; queued jobs explain disabled/not-ready channels in admin; saved bot credentials can be rechecked without re-entering the token. Token setup guidance now includes account verification scope. New event-related deliveries recheck visibility/preferences before sending; revoked deliveries are suppressed, not retried.
- B5: public/direct activity jobs are committed with domain changes. Event creation (including recurring occurrences), publication from draft, edits, cancellation and attendance changes produce activity; group creation/edits produce activity too. Public text includes the public title, action and event link, but no attendee names, RSVP answers, diet, addresses or invite tokens. Private activity goes to authorized linked recipients with DM notifications enabled. Drafts, deletion/purging, administrative/security changes and individual membership changes are deliberately excluded from this activity matrix. Already-existing events are not retroactively posted. Mastodon remote IDs are stored; automatic and manual retries retain the same idempotency key. The instance's own idempotency retention still limits guarantees after very long outages.
- B6: GET/POST `/api/v1/events/{id}/reminders`, recipient preview, host/manager authorization, five-minute persisted cooldown, and shared desktop/mobile/classic UI. Recipients are named invitees plus respondents who have not declined; an unredeemed anonymous invitation link has no person to remind. Automatic reminder state is independent. Results distinguish recipients, queued deliveries, people without queued external delivery, and drops; the demo simulates inbox notices without claiming external delivery.
- Delivery health groundwork for Sprint 16: `delivery.mail`, `delivery.mastodon` and `delivery.dropped` checks expose invalid/disabled required channels, old queues and failed jobs. SRE live target registration, alert routing and latency monitoring remain Sprint 16 work.

Verification: `make check` passed: 106 Rust tests, 3 gate tests, 140 UI tests, tool tests, all UI type checks, clippy, and production builds. All 16 browser tests passed, including three new regressions. Club House emits an initial-JS size warning (302.13 kB against a 300 kB warning budget); the production build succeeds. Live provider authentication and actual recipient delivery still require a real-account acceptance run; mock tests are not evidence that the deployed channel is configured correctly.

## Sprint 16–17 implementation, October 31

- **B7 — HTTP entry:** live port-80 probes reached `/plans`, `/notices`, `/trust` and the health endpoint. The intermittent listener failure was not reproduced. Club House's initial HTML now upgrades browser navigation on `http://party.local` to HTTPS, preserving path, query and fragment before authentication starts. Local development hosts and explicit ports are unchanged. Framework trust, CA, discovery and health paths retain their existing HTTP behavior. This is a browser entry fix, not a claim that a board without power/network can redirect; no shared framework listener was changed.
- **B8 — visible operations:** every Club House route has a persistent red alert when the health endpoint fails, warns, or cannot be reached. `/service-status` is public and shows safe check summaries, last successful check, retry, stale-data labeling, and an admin-only link to Channels. Failed checks cannot silently become healthy when a refresh fails. Polling is once per minute while visible, plus a visibility refresh, with one in-flight request and a 15-second timeout. Initial HTML has a loading/reload fallback; session-load errors, unknown URLs and lazy page-load failures have visible recovery UI.
- **B8 — health contract:** existing delivery checks now escalate queues older than 30 minutes to failure (10 minutes remains a warning); failed or overdue command polling/publication and a worker heartbeat older than three minutes also fail. Disabled integrations without pending work are not failures. Public summaries omit provider payloads, recipients and secrets. A single mutex-protected timestamp is the only new persistent-in-process worker telemetry; no new flash records or protocol.
- **B8 — external observer:** Mastomini's SRE defaults now include `https://party.local`, run every five minutes, and suppress routine all-clear posts. Unchanged unhealthy digests are limited to one per hour; independent alerts still run on each probe with their existing deduplication. Explicit saved settings remain authoritative. SRE measures the complete health request: five seconds warns, fifteen seconds fails; unreachable targets use its existing down finding. The existing independent ntfy/email path runs before the Mastodon digest; a Party-specific test proves an ntfy alert is attempted and recorded before a failing Mastodon post. No live alert was sent. These changes are in the sibling `mastomini_bots/src/bots/sre.rs` checkout and require its deployment as well as a configured independent alert channel.
- **B9 — dated notices:** NoticeView adds tags 11–13 for event start, effective end and status in the existing batched response. Desktop, phone and Classic group notices into Upcoming, Past, Cancelled and Other. Other contains undated polls, missing events and non-event notices. Sections recompute every 30 seconds while open, using the same effective-end semantics as events (including explicitly supplied day-long intervals). Read/unread behavior stays unchanged. Loading and errors are separate from a successful empty inbox. Demo response/schema match the API.

Validation: `make check` passed (108 Rust tests plus 3 gate tests, 143 UI tests, tool checks, clippy and production builds); the added publication overdue/recovery test also passed, bringing Party to 109 Rust tests. All 19 browser tests passed, with all 4 sprint regressions (including an additional lazy-download failure test) passing after the final page split and phone spacing changes. Mastomini bots passed all 207 library tests and clippy. Screenshots of the service failure page and both notice layouts were reviewed. The production initial-JS warning is 306.10 kB against a 300 kB warning budget; the build succeeds. Evidence is in ignored `api/.local/sprint16-17-evidence/`.

Operational acceptance still needs the owner's signed-in SRE settings: confirm Party appears in the saved targets, the bot is enabled, cadence is appropriate, and email or ntfy is configured independently of Mastodon. Source defaults alone do not prove live monitoring. See [the runbook](operations.md). Firmware/deployment and final validation results are recorded in DEPLOY.md.

## Confirmed decisions

- Public events produce public activity posts; private activity goes only to authorized recipients.
- On-demand reminders default to everyone invited who has not declined.
- Upcoming and past notices are grouped by the event's date, not delivery time.

## Sprint 14 — visible failures and reliable loading

### B1 — Mastodon/Mastomini account linking fails silently (P1)

**Evidence:** `ui/projects/local/src/app/pages/me.ts` catches linking failures but puts them in the Save form's error state, above the Mastodon section. There is no busy indicator or duplicate-click guard. `party-ng/src/api.ts` polls OAuth up to forty times and can fail at registration, polling, provider rejection or timeout. This explains poor feedback, but does not establish the live provider's failure cause.

**Work:** show progress and an accessible error beside the linking button; prevent duplicate attempts; trace OAuth stages. Reproduce against the configured household provider and inspect callback origin, trust anchor, worker progress and provider status. Check both Mastomini and external Mastodon.

**Exit:** a successful link returns with an identity; network failure, provider rejection and timeout all leave a useful visible error and console evidence, without secrets.

**Started:** local progress/error/duplicate-click changes and regression test; API/OAuth instrumentation. Live authentication remains to verify.

### B2 — console logging and error swallowing (P1)

**Evidence:** shared API requests had no console trace. Optional loads frequently use `catch(() => null/[])` or `catch(() => undefined)` in desktop/mobile pages, group loads, calendars and profile initialization. A failed load can therefore look like genuinely empty data. Worker commit errors already log in `api/src/work.rs`, while delivery outcomes mainly live in state.

**Work:** trace API operations, duration and failures centrally; trace meaningful action/worker transitions. Audit catches individually: expected permission/anonymous results may degrade gracefully, but required data must show an error and retry. Add request correlation and bounded backend logs for queueing, drops, attempts, retries, provider validation and publication. Never log PINs, OAuth tickets, tokens, private message bodies or raw provider responses.

**Exit:** reproduce failures at each boundary and find attributable console/worker evidence; required data failures cannot masquerade as empty data; logs contain no credentials.

**Started:** all calls through the shared API now log starts, successes and failures; OAuth logs start, redirect, provider failure and timeout. Redaction regression test added. Full swallowing audit and backend coverage remain.

### B3 — “no plans yet” flashes during load (P2)

**Evidence:** desktop and mobile Plans initialize lists to `[]`, immediately render empty text, then load. Both also converted failed overview loads into empty plans.

**Work:** separate loading, success-empty and error states; allow retry on failure.

**Exit:** delayed responses show loading, successful empty responses show empty text, failures show retryable errors, populated responses show plans on both layouts.

**Started:** implemented these states in both layouts. Build and regression verification recorded below.

## Sprint 15 — delivery and board activity

### B4 — Mastodon personal notifications absent (P1)

**Evidence:** `api/src/notify.rs` queues DMs only for supported notification kinds, a linked first identity, enabled DM preference and a configured bot. Notices coalesce while unread. `outbound.rs` sends only when the bot is ready; failed configuration can strand queued jobs. `work.rs` posts with `visibility: direct`, so an empty public profile does not prove DMs failed. Linking failure can also prevent eligibility.

**Work:** inspect live bot configuration and delivery queue without exposing tokens; test eligibility, coalescing, trust routing, token scopes, remote HTTP failures and retries. Expose skipped/blocked delivery reasons. Fix queue-drop accounting: `enqueue` currently increments MAIL's dropped counter even for a dropped DM.

**Exit:** an authorized test recipient gets invitation/change/reminder DMs; failures and blocked queues appear in admin diagnostics and health; recovery does not duplicate delivery. Coordinate any live test messages with the owner.

### B5 — @party activity feed is missing (P1)

**Evidence:** outbound jobs handle mail and direct messages. The inspected code has no general public board-activity publication pipeline; personal notifications are deliberately not a record of every action. This is missing behavior as well as a possible delivery issue.

**Work:** define an activity matrix for event creation/changes/cancellation, RSVPs, groups and other board actions. Queue allowed public event activity transactionally; send private activity only to recipients who may see it. Reuse retry/idempotency behavior, add public status job dispatch, avoid replaying historical private data, and record remote post IDs/outcomes. Start with event lifecycle actions, then complete the matrix.

**Exit:** each supported action creates the appropriate post promptly; retries/restarts do not duplicate it; private titles, attendee details and answers never enter public posts. Owner has confirmed the visibility rule above.

### B6 — send reminders on demand (P2)

**Evidence:** `State::send_reminders` in `api/src/events.rs` handles scheduled reminders and marks events reminded. No manual reminder API was found in the app routes; organizer DSL reminders remain in the original future plan.

**Work:** add an authorized host/group-manager action with recipient preview/count, defaulting to invited people who have not declined. Reuse notification preferences and delivery queue; retain normal automatic reminders. Add duplicate-submit protection, a cooldown, and clear queued/skipped results; never label queueing as successful delivery.

**Exit:** unauthorized users cannot send, declined recipients are excluded, eligible invitees receive their enabled channels, and repeated clicks do not create a burst. Scheduled reminder behavior remains intact.

## Sprint 16 — transport and operational detection

### B7 — HTTP entry point gives no response (P1)

**Evidence:** `api/Cargo.toml` explicitly says plain HTTP remains available when HTTPS is enabled. S3 transport setup is delegated to miniframework; this is not enough evidence to blame browser upgrade behavior or remove HTTP support.

**Work:** compare port 80/443 reachability, DNS/mDNS, response timing and active firmware configuration. Inspect framework listener behavior under TLS load. Make HTTP entry consistently useful, preferably redirecting browser navigation to the canonical HTTPS origin while preserving required framework discovery/provisioning paths. Test deep links and callback/session behavior.

**Exit:** typing `party.local` or opening `http://party.local/plans` reliably reaches usable content, with no dead entry point; HTTPS remains functional under concurrent requests.

**Live probe:** on October 31, HTTP `/plans` returned 200 in 2.78 seconds (2.75 seconds connecting). Default Windows curl HTTPS failed its certificate revocation check. With `--ssl-no-revoke` (revocation checking disabled for this diagnostic only), the HTTPS health endpoint responded successfully. The reported intermittent HTTP failure is not yet reproduced; no certificate or transport settings were changed.

### B8 — SRE never detects notification failure (P1)

**Evidence:** Party already enables miniframework's `ops` feature. `App::checks()` in `api/src/api.rs` reports storage only. The reusable contract is `GET /.well-known/ops/health`, implemented in `../microcontroller/miniframework/crates/miniframework/src/ops.rs`. Mastomini's SRE reads it in `../mastomini/mastomini_bots/src/bots/sre.rs` and handles generic `check.warn`/`check.fail`. Its default targets omit Party; persisted live settings may differ.

**Work:** extend `Service::checks` with stable app-specific checks for enabled-but-invalid channels, delivery backlog age, permanent failures, drops, stalled worker/poll/publication and observed latency. Distinguish intentionally disabled integrations from broken required integrations. Emit bounded, public-safe summaries, measurements and runbook hints. Verify Party is in live targets and check notification policy/cadence. Use a delivery-independent alert path for Mastodon outages; missing external probes must detect a completely dead board.

**Exit:** injected invalid token, stalled queue, network outage and slow/unreachable app each create the expected health state and SRE finding, then recover cleanly. The owner receives an alert even when Party's own Mastodon channel cannot send. No new bespoke reporting protocol is necessary for the first version.

**Live probe:** deployed build `7ddc472+` returned overall `ok` with framework and storage checks only; no delivery/channel health checks were present. This confirms the detection gap on the running board, independently of whether its SRE target is configured.

## Sprint 17 — notices organized by event date

### B9 — upcoming and historical notices are mixed (P2)

**Evidence:** desktop `/notices` and mobile inbox render a flat list and convert failed loads into empty notices. Inbox creation time and event time are different concepts.

**Work:** partition by the related event's effective end (including all-day events), with upcoming first and past separate. Keep undated polls, cancelled/deleted events and non-event notices in explicitly defined sections; preserve unread/read behavior. Supply date/status metadata in a batched API response if needed, avoiding one request per notice on the board. Show loading and errors separately.

**Exit:** upcoming notices remain visible above history; an event crosses to past at its effective end; undated/missing events are handled intentionally; loading/failure never says no notices. Owner confirmed event-date grouping.

## Sequencing and verification

Sprint 14 supplies evidence for Sprint 15. Sprint 16 health instrumentation can start alongside delivery work and is required before calling delivery reliable. Sprint 17 is independent once event metadata semantics are settled. These are scoped work batches, not calendar-duration estimates.

Before deployment, inspect the combined diff with existing local changes, run focused UI/Rust checks for the touched layers, and use the repository's deployment runbook for firmware. The first local slice does not claim to fix the live OAuth transport or DM delivery failure.

Verified locally on October 31: 22 focused Vitest tests passed (API/session/OAuth/log redaction, profile linking, and desktop/mobile plans state transitions); `ng build ui-clubhouse` passed; `git diff --check` passed. No firmware deployment or live notification send was performed. Browser visual verification and live OAuth reproduction remain open.
