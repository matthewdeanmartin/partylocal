# Deploying party

## Board identity

| | |
|---|---|
| Board | ESP32-S3 N16R8 (16 MiB flash, 8 MiB octal PSRAM) |
| MAC | `ac:a7:04:2c:29:9c` (the household's former mastomini S3, retired 2026-10-21; native USB, COM11 on the build PC) |
| Hostname | `party.local` |
| State | `partydata` NVS partition (7.5 MiB), never erased by firmware |
| Address | 192.168.1.161 (DHCP) |

The household's other N16R8s run the bots and NanaCoin (mastomini moved to
an ESP32-P4). Never
flash one of those. `tools/deploy-s3.py` has no default MAC on purpose:
`make flash` and `make update` need `MAC=` and refuse a board that doesn't
match.

## Rules for agents

- Ask the owner before any flash. Read the MAC first.
- After the first install, use `make update` (app only). `make flash` erases
  the whole board.
- Read the board's `/api/v1/log` and `/api/v1/sys` rather than long serial
  captures.
- **This board may not start by itself after flashing.** The script's reset
  (and esptool's `--after hard_reset`) can leave it with only the red power
  LED lit: the status pixel stays dark and it isn't on the network. Press the
  board's RESET button; it then boots and shows the Morse "party time"
  blinks. Opening its native USB port also resets it into the bootloader
  ("waiting for download"), so don't read serial to check on it. Other S3s,
  of the same family, boot without this.

## Deployments

- **2026-10-21, first install.** `make flash PORT=COM11 MAC=ac:a7:04:2c:29:9c`
  on the S3 that ran mastomini until that day (the household moved to the
  ESP32-P4; its data is on the P4 and in an encrypted export, so the owner
  declined a 16 MB backup: reading flash over this USB takes far too long).
  `make test` green (45 Rust, 10 UI). Plain HTTP build `6f335bf+`, app
  1,696,096 bytes (40.4% of app0), Wi-Fi from the environment,
  `PARTY_SETUP_CODE` from `party/.env`. Erase 6.4 s, app written in 9.4 s,
  booted without a manual reset. `/api/v1/status`: setup needed, setup code
  required, clock synced. `/api/v1/sys`: 93 KB internal free (largest block
  31 KB), 7.6 MB PSRAM free, RSSI -70 dBm. Not yet claimed by the admin;
  the Sprint 0 gate (`GATE=1`) has not been run.

- **2026-10-21, Sprints 3-8, app-only.** `make update PORT=COM11 MAC=ac:a7:04:2c:29:9c`.
  Plain HTTP, app 2,417,040 bytes (57.6% of app0), written in 14.5 s, verified,
  reset by the script. Afterwards: `/api/v1/status` has the new fields,
  `/api/v1/events` answers, health ok, and "Every record loaded" with 2 people and 1
  group kept. `/api/v1/sys` at 6 s uptime: 67.6 KB internal free (was 78.9 KB
  before; the worker's 20 KB internal stack), largest block 31 KB (unchanged),
  7.6 MB PSRAM free. The build string still reads `6f335bf+`, because the work isn't
  committed. Email, the bot and publication aren't set up yet.

- **2026-10-21, status light, app-only.** The framework's status light can now
  drive a WS2812 pixel (`Led::ws2812`, RMT, mastomini's timing). party lights GPIO 48:
  dim blue is "on", amber means connecting (no Wi-Fi), red means trouble.
  It shows the power-on code (1.5 s on, then 1–6 flashes for the reset reason), a
  failed startup step's number, and while healthy "It is party time!" in Morse.
  App 2,437,280 bytes (58.1%), written in 15.3 s, verified. Boot log: `Status WS2812
  pixel: reset "USB" (2 flashes)`; `/api/v1/sys` light status `healthy`; health ok.

- **2026-10-24, Club House UI, app-only.**
  `make update PORT=COM11 MAC=ac:a7:04:2c:29:9c` (MAC read and matched).
  The board's UI is now Club House (`BOARD_UI=ui-clubhouse` in the
  Makefile, 192 KiB gzipped), which includes the Classic admin, channels,
  invitation and Mastodon sign-in screens. The API now also lists the
  invitation, channel and sign-in messages in `/api/v1/schema` (without them
  those Classic screens couldn't decode replies). No change to stored data.
  Plain HTTP, app 2,518,288 bytes (60.0% of app0), written in 15.9 s,
  verified, reset. Tested beforehand on the desktop server with the same
  bundle (setup, group, event, answer, admin, channels, invitation link).
  The board was off the network before and right after the flash (no output
  on the native USB console either); it came up once the owner pressed RESET
  (see Rules).
  Afterwards: build `a78192d+`, `<title>Club House</title>`, `/m/e/1` served,
  98 messages in the schema (MailView, InviteView… present),
  `setup_needed: false` (accounts kept). `/api/v1/sys` at 15 min uptime,
  reset reason "power on" (the RESET button): 56 KB internal free, largest block 31 KB,
  low-water mark 11.5 KB, 8.0 MB PSRAM free.

## Build

```sh
make firmware                 # plain HTTP; Wi-Fi from .env (PARTY_WIFI_SSID / WIFI_SSID ...)
make firmware TRANSPORT=https # default; needs `make certs` first (party.local from the household CA)
make firmware GATE=1          # Sprint 0 measurement build, never a release
```

The image, bootloader, partition table and `deployment-images.json` land in
`api/.embuild/`. `manifest.py` checks the partition table against
`api/partitions.csv` and the app's size against `app0` (4 MiB).

## First install

```sh
make flash PORT=COMn MAC=xx:xx:xx:xx:xx:xx
```

Then, straight away, open `http://party.local/` and claim the admin account.
The first visitor becomes admin. Optionally build with `PARTY_SETUP_CODE` to
gate that.

## Update

```sh
make update PORT=COMn MAC=xx:xx:xx:xx:xx:xx
```

It refuses unless the board already has party's exact partition table. NVS
and `partydata` survive.

## Sprint 0 gate

With a `GATE=1` build on the board (the endpoints are open, which is why it is
never a release):

```sh
curl -X POST 'http://party.local/api/v1/gate/storage?records=20000&bytes=200'
curl -X POST 'http://party.local/api/v1/gate/crypto?bytes=262144'
curl -X POST 'http://party.local/api/v1/gate/outbound?secs=300'   # while a bench loads the server
curl 'http://party.local/api/v1/gate'                             # results
curl 'http://party.local/api/v1/sys?fmt=json'                     # heap, largest free block
```

Record the results in [spec/measurements/s3-gate.md](spec/measurements/s3-gate.md).

## 2026-10-25 — Interface sprints 1–6 deployed

Owner requested deployment. Built committed revision `7ddc472` with plain
HTTP (`esp32`, no gate), then ran
`make update PORT=COM11 MAC=ac:a7:04:2c:29:9c`.
Network and USB MAC matched; the updater verified the existing partition
table and wrote only app0. App image: 2,572,704 bytes (61.3% of 4 MiB),
written in 16.8 seconds with flash hash verified. NVS and partydata kept.

The board booted automatically after USB reset. Both its IP and party.local
returned build `7ddc472`, `setup_needed: false`, and a synchronized clock.
Health was healthy at 18 seconds: 42,819 bytes internal free, largest block
24,576 bytes, 8,021,452 bytes PSRAM free. No startup errors were observed;
the HTTP-only warning is expected for this build.

Verified all 42 served UI files byte-for-byte against the production build
(including lazy feature styles), plus SPA deep links for mobile events,
people, text mode and full event tools. No live user records were modified
for verification. Authenticated workflows were covered by the preceding
sprint tests, not repeated against household data during deployment.

## 2026-10-27 — Default household and event fixes, app-only

Owner requested a default household and USB deployment. Updated COM11 after
reading and matching ac:a7:04:2c:29:9c; the guarded updater also verified
16 MiB flash and the existing partition table. Wrote only app0, preserving
NVS and partydata. Image: 2,574,480 bytes (61.4%), SHA-256
bed2a2430944861b83dc77fb00cdbbe33bcdfe9447c6053cb952360bd40dfc3b.
Flash completed in 16.1 seconds and its hash verified. Build is 7ddc472+
(uncommitted working-tree changes), plain HTTP, no gate.

Includes multi-day calendar bounds, year labels, existing-account invitations,
ICS name parameter encoding, and household setup guidance. Empty household
lists migrate to a persisted “My household”; the last household cannot be
deleted, but can be renamed. Existing households and memberships are retained;
the migration does not assign people or grant household access.

Validation: make check passed (101 Rust tests, 3 gate tests, 133 Angular tests,
5 asset diagnostic tests, type checks, clippy, and production builds). Two
Playwright regressions passed, covering multi-day bounds and automatic selection
of the default household after migration.

Post-flash verification completed after the board returned with a power-on reset.
Build 7ddc472+ serves all 42 assets byte-for-byte matching the flashed bundle,
including lazy feature styles. Metrics report one household, two people and five
groups; setup remains complete and all records loaded. No live user records were
changed for verification.

The health endpoint reports low internal memory: about 13 KiB free, 7.5 KiB
low-water mark, and a largest block around 8 KiB, despite about 8 MB PSRAM free.
There were no failed allocations, server errors or Wi-Fi disconnects during the
check. Static asset truncation was not reproduced or proven fixed by this update;
low internal memory is a concrete lead for further investigation.


### 2026-10-27 follow-up: HTTPS deployment

The earlier app-only update was built with the old `TRANSPORT=http` default.
Live HTTP works; port 443 refuses connections. This is a deployment transport
selection error, not evidence of a browser certificate failure. Existing email
invitations use HTTP. No server certificate pair existed locally before this
follow-up; `make certs` issued party.local using the existing household CA.

- Firmware now defaults to HTTPS (HTTP remains available). The image manifest
  transport must match `make update TRANSPORT=...` before serial access; a plain
  image cannot silently replace the intended HTTPS image. Use `TRANSPORT=http`
  explicitly for an intentional HTTP-only build.
- Outbound invitation/notification and OAuth website URLs follow the compiled
  transport. Already-sent HTTP invitation links remain usable.
- Reduce the internal-preferred malloc threshold from 16 KiB to 1 KiB, matching
  ops' PSRAM policy, to leave internal RAM for task stacks and network needs.
  Keep existing stack sizes, reserve and connection limits. Verify live heap
  minima after USB installation; this change is not yet measured on party.
- Avoid restarting the same invitation navigation when the phone view has no
  alternate route. Signed-out phone deep-link regression passes without
  consuming the invitation. This does not establish the cause of the wife's
  browser's "too many retries" error.
- `make check` passes (134 Angular tests), all 3 browser regressions pass,
  and deployment transport checks (3) plus asset diagnostics (7) pass.
- HTTPS devices must trust the existing household CA; its public certificate
  is served at `http://party.local/ca`. Do not create another CA.
- First HTTPS USB update on COM11 passed flash hash verification but failed
  startup: internal free 70,247 bytes, largest block 31,744, too small for the
  32 KiB serving stack. No user records were erased.
- Corrective candidate puts the 24 KiB TLS handshake stack in PSRAM
  (`psram_stacks=true`, `SPIRAM_ALLOW_STACK_EXTERNAL_MEMORY=y`). The serving
  loop and outbound worker, which can write NVS, retain internal stacks.
  Live verification follows below.


Corrective HTTPS update completed on COM11, MAC `ac:a7:04:2c:29:9c`.
App-only write and flash hash verified; NVS/partydata kept. Image
2,589,376 bytes, SHA-256
`d803563e05fb7a5dbd5368b993f7157aca1680980226b4b957929634f445c9ff`.

Live checks: HTTPS certificate verifies against the household CA; HTTPS status
reports `secure=true`, `setup_needed=false`. HTTP status and a non-redeeming
invitation-shaped URL return 200. All 42 bundled assets match the candidate's
decoded gzip bytes exactly. Concurrent HTTPS probe (1/3/6 large JS downloads
plus JSON API, both cold and reused connections) passed all 20/20 JS and 6/6
API requests, with zero rejected connections, TLS failures or API errors.
After probes: internal free 74,215 bytes, minimum 63,059, largest 31,744;
PSRAM minimum 7,357,580. Wi-Fi -65 dBm and zero disconnects at this location.
This validates the current board here, not the wife's physical phone/browser
or future signal conditions downstairs. Her real invitation was never redeemed.

## 2026-10-31 — Sprint 14–15 reliability and notifications, app-only

Owner requested two sprints and connected the board for deployment. Read COM11's
MAC as `ac:a7:04:2c:29:9c`; guarded `make update` matched the MAC, 16 MiB flash
and existing partition table. Wrote only app0; NVS and partydata preserved.
HTTPS, no gate. Image 2,609,280 bytes (62.2%), SHA-256
`504d27b956859456cd6fe15a4b488951217c940efa88bda5cac9bfb7d9bfe799`.
Flash completed in 16.4 seconds and hash verified.

Includes API/OAuth/action/delivery diagnostics, visible OAuth callback failures,
loading/error states, public/private activity posts, manual reminder preview and
cooldown, channel-aware drop accounting, delivery health checks, and preventing
an exhausted email budget from blocking Mastodon. Details and activity coverage
are in `spec/bug-sprints-2026-10-31.md`. No historical activity backfill.

Validation: `make check` passed (106 Rust tests, 3 gate tests, 140 UI tests,
tool tests, type checks, clippy, production builds). All 16 browser tests passed.
Club House's initial JS warns at 302.13 kB against a 300 kB warning budget;
the production build and firmware size checks pass.

Immediately after USB reset the board was offline, consistent with the documented
physical-reset quirk. After the owner pressed RESET, HTTPS returned successfully
with household-CA verification, `secure=true`, `setup_needed=false`, and a synced
clock. All stored records loaded (2 people, 5 groups). All 42 bundled assets match
the deployed image's decoded gzip bytes. Concurrent HTTPS checks passed all 20 JS
and 6 API requests across cold and reused connections at concurrency 1, 3 and 6.
No rejected connections or API errors; the one TLS failure from the earlier
aborted startup probe did not increase during the concurrency checks.

Live delivery health reports email ready with no failed jobs and Mastodon ready
with 3 failed stored jobs, now surfaced as a failing health check. The configured
bot is `@party@mastomini.local`, not `@party@party.local`. The browser was signed
out; admin inspection of those failures remains pending. Live OAuth authorization
and external message receipt have not been exercised. No historical jobs were
retried or test messages sent during deployment verification. Sprints 16–17
(transport/SRE integration and notice date grouping) remain planned.
Build/check/flash logs are in gitignored `api/.local/sprint14-15-evidence/`.

## 2026-10-31 — Sprint 16–17 operations and dated notices

Continued the owner's app-only deployment workflow on the same Party board.
Candidate HTTPS image: 2,615,552 bytes (62.4% of app0), SHA-256
`b03009fcea443f25a413af8531ed9276f8bf6e95d000f120624343c96a9ba276`.
The guarded updater targets COM11 / `ac:a7:04:2c:29:9c`, preserves NVS and
partydata, and writes app0 only. Flash and post-boot results follow below.

Includes the persistent health warning banner, public `/service-status`, startup,
missing-page and lazy-page error recovery; browser HTTP-to-HTTPS entry preserving
deep links; worker/poll/publication and aged-queue health failures; batched notice
event metadata with Upcoming/Past/Cancelled/Other sections on all three views.
Details and limitations: `spec/bug-sprints-2026-10-31.md`, `spec/operations.md`.

Validation: `make check` passed (108 Rust plus 3 gate tests, 143 UI tests, tools,
clippy and production builds); the subsequent publication-stall test passed too
(109 Rust total). All 19 existing/new browser tests passed; the four final sprint
regressions, including lazy-page failure, passed after the final UI split/spacing.
Reviewed desktop and 390px phone screenshots. Final firmware build passed,
bundling 43 assets. Initial JS is 306.10 kB against a 300 kB warning budget;
this is a warning, not a build failure. Evidence: ignored
`api/.local/sprint16-17-evidence/`.

The separate Mastomini SRE source changes passed 207 library tests and clippy.
They include Party in default targets, five-minute defaults, observer-side latency
checks and throttling unchanged unhealthy digests to hourly while independent
alerts retain their existing deduplication. The SRE board has NOT been flashed;
its saved live targets/schedule and independent alert route remain unverified.
No live notification test or retry was sent.

## 2026-10-31 — Delivery retry layout and Mastodon threads, app-only

Owner resumed deployment after a hold. COM11 matched Party MAC
`ac:a7:04:2c:29:9c`, 16 MiB flash and the existing partition table.
`make update PORT=COM11 MAC=ac:a7:04:2c:29:9c TRANSPORT=https` wrote app0 only,
preserving NVS and partydata. Image: 2,625,824 bytes (62.6%), SHA-256
`358b49d5e6a7ab3722715f7363045f77e252274045704fcdc899698b65eebfff`.
Flash took 16.5 seconds and its hash verified.

Includes the responsive Delivery grid with prominent left-column retry buttons,
busy protection, and instance-limit-aware Mastodon reply threads. Thread plans,
progress and per-part idempotency keys survive retries/reboots; private recipient
prefixes are retained on each part. Prepared validation passed make check,
84 final library tests, clippy, and all 22 browser tests.

The board initially stayed offline after USB reset, then returned with a power-on
reset. Household-CA-verified HTTPS succeeded; all 43 served assets matched the
candidate bundle byte-for-byte. Setup remains complete, every record loaded
(2 people, 5 groups), and the clock synchronized. Final health is ok, including
Mastodon configured/ready with zero queued and zero failed deliveries. The three
jobs already queued at startup drained through the normal worker; no manual retry
or test message was sent during verification. Remote timeline rendering was not
independently inspected. Evidence: api/.local/threading-evidence/.

## 2026-12-20 · Board-served Shoji UI

Updated Party on COM6, ESP32-S3 N16R8, base MAC `ac:a7:04:2c:29:9c`.
The guarded HTTPS app-only update matched the existing partition table and
wrote only the image at `0x20000`. NVS and partydata were kept. The image
was 2,649,696 bytes (63.2% of app0). Writing took 16.7 seconds. The flash
hash verified. App image SHA-256
`eded0890b9171ac123c6be3acfd4f53813c1c63f16b9bdae3e04ef027c60a16e`.

After reboot, TLS verification with the household CA passed. Setup remained
complete and the clock synchronized. Health initially reported warn, then ok.
The gzip web entry point returned 200. REST retained four public clubs and
six events. The catalogue at `/.well-known/miniframework` now advertises
`rel=shoji` at `/api/v1/shoji`. The thumbOS viewer verified the app identity,
guest screen, navigation and health link. A public event detail also loaded.
The Party Rust suites passed (84 library and 27 integration tests).
Sign-in, club creation, event scheduling and RSVP writes used disposable
memory stores exclusively. See `microcontroller/thumbos/docs/board-served.md`.
