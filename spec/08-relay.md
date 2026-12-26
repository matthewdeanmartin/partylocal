# 08: The optional mailbox (relay)

**Optional, never required.** The baseline (Pages, a Mastodon bot, Brevo) has to stay something a
non-professional can install. The mailbox adds answers from people with neither an account nor a visit to the house.

The Worker is [`mailbox`](https://github.com/matthewdeanmartin/microcontroller/tree/main/apps/mailbox) in the
microcontroller repository, shared by every app that wants one. Party owns a **box** in it, and nothing else.

```
companion browser ── POST messages ──► mailbox ◄── POST sync ── board (outbound only)
                  ◄─ GET messages ────         ── messages ──►
```

## What it adds

| Without it | With it |
|---|---|
| Remote answers need a Mastodon account | Anyone with a personal link can answer, **including email-only people** |
| "Sent" becomes "confirmed" after a poll, a publication and a cache | The page hears the board's answer in under a minute |

## Who is believed

The mailbox can read, lose, delay, reorder and repeat messages, so the board trusts nothing it says.

- **A personal link** is `#/k/<person>.<personal key>.<generation>.<mailbox signature>[/<event>]`. The last two parts only
  allow leaving a message. The personal key signs. It never leaves
  the page, which keeps it in memory and never saves it.
- **A message** is `{"v":1,"line","t","mac"}`, where `mac` is HMAC-SHA-256 with the personal key over
  `party.v1.command\n<person>\n<message id>\n<t>\n<line>`. `api/src/relay.rs` and `party-core/relay.ts` share a test vector.
- **Repeats** get the first answer again and don't run again. The effect, the message id and the answer are saved in one
  commit. The person's id has to be spelled the one normal way, or `+2` would be a new message from person 2.
- **Forgetting is safe.** The board remembers 64 messages. When it drops one, it refuses everything signed before it. Only
  verified times count, so junk can't move that line.
- **Late delivery** can't undo a newer answer to the same event. Messages older than 8 days, or more than 15 minutes
  ahead of the board's clock, are refused.
- **A new link** cancels the old one on the board at once, and at the mailbox on the next sync.

## What the mailbox can see

Who answered which event number, when, and with what. **Never a title, a name, an address or a note:** the board answers with
an event number and a short code, and a hidden event looks the same as a missing one. Only `rsvp E<id> …` runs. Everything else
in the bot's language is refused, because looking up a name would search private events.

## On the board

- It polls every 30 seconds by default, and at once while there is more to do. Quiet polls don't write to flash.
- Invitation, change and reminder emails carry the person's link, so an invited person can answer a private event
  without ever visiting. The page shows no details for it, only its number.
- The published manifest names the mailbox and box. The admin page (Channels → Mailbox) holds the key, write-only.
- `relay.poll` in the ops health check warns when the mailbox can't be reached.
- Turning it off drops it from the next manifest, and the buttons disappear.

## Not built

- Private calendar URLs (`/cal/<h>.ics`), which the first design had.
- Guests, bring lists, rides and shifts from the companion site.
- Showing private events' details, which needs sealed data (Sprint 9).
- **Links for one event only.** Today a link answers any event as that person. A key per person and event, derived on
  the board, would limit a forwarded email to one answer. It changes the board, the emails and the page.
- Encrypting messages, so that the mailbox couldn't see event numbers either.

`make relay-walk` runs the Worker, the board's server and the companion site together on one PC.
