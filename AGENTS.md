# party: agent notes

Clubs, parties and RSVPs for a household, served from an ESP32-S3 at `party.local`.
Built on miniframework, which must be cloned beside this repo (`../microcontroller`).

## Where things are

| Path | What |
|---|---|
| `api/` | The server and the `party-s3` firmware. Routes are in `src/api.rs` and `src/api_more.rs`, storage in `src/records.rs` |
| `ui/` | Angular workspace: `local` (on the board), `companion` (Cloudflare Pages) and its demo |
| `tools/` | Build script, manifest checks, first install |
| `spec/` | What to build and in which order |

## Commands (Git Bash)

```sh
make check       # the full gate, same as GitHub Actions
make run         # API on http://127.0.0.1:8090
make run-bundle  # UI and API together
make demo-local  # the public demo, no board
```

## The board

One ESP32-S3 N16R8, MAC `ac:a7:04:2c:29:9c`. It holds real people, events and RSVPs in the
`partydata` partition. The app must fit 4 MB.

Board work follows [../microcontroller/miniframework/docs/BOARDS.md](../microcontroller/miniframework/docs/BOARDS.md): `make firmware`,
`make image-check`, `make update PORT=`, `make undo PORT=`, `make probe ADDRESS=`.
**Never flash, erase, restart or relayout a board unless the owner asked for that in this
conversation.**

## Rules

- **Wire and storage numbers are forever.** In `message!`, append fields with new numbers; never renumber or reuse one. New firmware must read what old firmware stored.
- Before writing something general, look in miniframework (`docs/RECIPES.md`, "Share code between apps"). Do not copy it here.
- The companion site and the demo are public. Never put real names, addresses or event details in them.
- No test posts to Mastodon and no messages to real people.

Leave commits, branches and tags to the owner unless asked. No co-author or generated-by lines.
