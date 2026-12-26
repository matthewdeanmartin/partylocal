# Installing party's outside world

The board works on its own at `http://party.local`. This guide adds what
reaches people outside the house, in the order the sprints built it:
email (Brevo), a Mastodon bot, and the companion site on GitHub Pages. Each
part is optional. None of them opens the board to the internet: it only ever
makes outbound connections.

Secrets are pasted into the board's **Admin → Email, bot and companion
site** page. The board keeps them, never shows them back (only their last
four characters), and isn't encrypted at rest. Anyone with the board and a
USB cable could read them.

## 1. Email (Brevo)

1. Make a free Brevo account. Under **Senders**, add and verify the address
   the board sends from.
2. Under **SMTP & API → API keys**, create an **API key** (`xkeysib-…`). An
   SMTP key (`xsmtpsib-…`) won't work.
3. Paste it on the board. It checks the key and finds the sender: the state
   goes `checking` → `ready`.

The board sends invitations, changes, reminders and cancellations, with
calendar invitations attached. At most 100 a day (Brevo's free plan allows
300). Replies go to the host's own email, not the board.

## 2. The Mastodon bot

1. Make an account for the bot on an instance (mastodon.social to start),
   and tick "This is a bot account" in its profile.
2. In its **Preferences → Development**, create an application with the
   scopes `read:notifications read:statuses write:statuses`, and copy its
   access token.
3. Paste the instance and token on the board. It checks them and shows the
   bot's handle.

People link their own Mastodon accounts on their profile (Me → Mastodon). Then
they can message the bot privately (`going E12`, `events`, `help`). The first
check only finds where "now" is: nothing sent before the bot was set up runs.

To let people sign in with Mastodon, add their instances under **Sign in
with Mastodon**.

## 3. The companion site (Cloudflare Pages, with its data on GitHub Pages)

Everything published is public, history included, so the board only
publishes public groups' public events, without addresses
(`spec/05-companion-site.md`). You need a free account at each.

**The data:**

1. On GitHub, make an empty public repository, `party-data`. The board writes it.
2. Make a **fine-grained personal access token**: repository access **only
   `party-data`**, permission **Contents: read and write**. Give it an expiry
   you'll remember. When it runs out, publication stops and the board's admin
   page says so.
3. On the board: data repo `you/party-data`, branch `main`, the token, and the
   site's address from step 6, such as `https://ourparty.pages.dev/`. Then
   **Publish now**. The first publication creates the branch.
4. In `party-data` → Settings → Pages: deploy from the branch `main`, folder
   `/` (root).

**The site.** It gets a Cloudflare Pages project **with nothing else in it**.
People open it with a personal link, and any other page at the same address
could interfere with it. All the GitHub Pages sites of one account share one
address, so don't put it there.

5. Clone [microcontroller](https://github.com/matthewdeanmartin/microcontroller)
   beside this repo. In its `apps/mailbox`, run `make install cf-login`, which
   installs and signs in Cloudflare's tool.
6. Here, once: `../microcontroller/apps/mailbox/node_modules/.bin/wrangler pages project create ourparty --production-branch main --force`.
   It prints the site's address. (`--force` makes a Pages project; without it, the tool sets up a Worker.)
7. Now and after each change to the site:

   ```sh
   make deploy-site PAGES=ourparty DATA=https://you.github.io/party-data/
   ```

   Add `MAILBOX=https://…` if you set up section 4. The page may connect to
   those two places and nowhere else.

After a change on the board, expect the site to catch up within about 20
minutes: the board publishes at most every 10, and GitHub Pages caches for about 10.

## 4. Answers from anywhere (Cloudflare, optional)

With this, people answer from the companion site with only their personal link: no account, no app. The board
still makes only outbound connections. You need section 3 first.

1. Follow [the mailbox's deployment guide](https://github.com/matthewdeanmartin/microcontroller/blob/main/apps/mailbox/DEPLOY.md).
   Name a box `party`. **On a paid Cloudflare plan, set the spending limits it describes first.**
2. In the mailbox's `wrangler.toml`, set `ALLOWED_ORIGINS` to your site's origin, such as
   `https://ourparty.pages.dev`, and deploy again. Publish the site again with `MAILBOX=` (section 3, step 7).
3. On the board, open **Channels → Mailbox**. Paste the mailbox's address, `party`, and the box's key.
   The state turns to `ready` within a minute.
4. **Publish now**, so the site learns about the mailbox.
5. People copy their link again from their profile. Invitation emails include it from now on. The site never saves the
   link, so they open it again each time they want to answer.

`python tools/setup-outside.py` does the board's part of sections 3 and 4 for you. It reads the GitHub token
(`PARTY_TOKEN`) and the box key from files, and asks for an admin's PIN. Run it with `--help` first.

**A personal link is like a house key:** whoever has it can answer as that person. "New link" on their profile
cancels the old one.

The mailbox works only in a site built with `MAILBOX=` set to it.
