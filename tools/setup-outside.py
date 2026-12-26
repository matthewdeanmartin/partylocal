"""Turns on Party's companion site and mailbox, on the board.

Reads the GitHub token and the mailbox key from their files, and asks for an
admin's name and PIN. It prints neither secret and stores nothing.

    python tools/setup-outside.py
"""

import argparse
import getpass
import http.client
import json
import re
import ssl
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def dotenv(path: Path, name: str) -> str:
    found = re.search(rf"^\s*(?:export\s+)?{name}\s*=\s*(.+?)\s*$", path.read_text("utf-8-sig"), re.M)
    if not found:
        sys.exit(f"{name} is not in {path}")
    return found[1].strip("\"'")


class Board:
    def __init__(self, host: str, address: str) -> None:
        self.host, self.cookie = host, ""
        context = ssl.create_default_context(cafile=str(ROOT / "api/certs/household-ca.crt"))
        self.connect = lambda: http.client.HTTPSConnection(host, 443, context=context, timeout=30)
        if address:
            import socket

            real = socket.getaddrinfo
            socket.getaddrinfo = lambda h, *a, **k: real(address if h == host else h, *a, **k)

    def call(self, method: str, path: str, body: dict | None = None) -> dict:
        link = self.connect()
        headers = {"Content-Type": "application/json", "Accept": "application/json", "Origin": f"https://{self.host}"}
        if self.cookie:
            headers["Cookie"] = self.cookie
        link.request(method, f"/api/v1/{path}?fmt=json", None if body is None else json.dumps(body), headers)
        reply = link.getresponse()
        data = json.loads(reply.read() or b"{}")
        if cookie := reply.getheader("Set-Cookie"):
            self.cookie = cookie.split(";")[0]
        if reply.status >= 300:
            sys.exit(f"{path}: {data.get('message', reply.status)}")
        return data


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("--host", default="party.local")
    p.add_argument("--address", default="", help="the board's IP, if its name doesn't resolve")
    p.add_argument("--env", type=Path, default=ROOT.parent / ".env", help="has PARTY_TOKEN")
    p.add_argument("--keys", type=Path, default=ROOT.parent / "microcontroller/apps/mailbox/.env.cloudflare.json")
    p.add_argument("--owner", default="matthewdeanmartin")
    p.add_argument("--site", default="https://partylocal.pages.dev/", help="the companion site's address")
    p.add_argument("--mailbox", default="https://mailbox.matthewdeanmartin.workers.dev")
    o = p.parse_args()
    token = dotenv(o.env, "PARTY_TOKEN")
    key = json.loads(json.loads(o.keys.read_text("utf-8"))["BOX_KEYS"])["party"]

    board = Board(o.host, o.address)
    me = board.call("POST", "auth/pin", {"login": input("Your name or email on Party: ").strip(), "pin": getpass.getpass("PIN (hidden): ")})
    if me.get("role") != "admin":
        sys.exit("That account isn't an admin.")
    board.call("PUT", "admin/publish", {"repo": f"{o.owner}/party-data", "branch": "main", "token": token, "site_url": o.site, "every_minutes": 10})
    board.call("PUT", "admin/relay", {"url": o.mailbox, "box_name": "party", "key": key, "poll_secs": 30})
    print("Saved. Waiting for the board to use them...")
    for _ in range(24):
        time.sleep(5)
        publish, relay = board.call("GET", "admin/publish"), board.call("GET", "admin/relay")
        if publish["state"] != "waiting" and relay["state"] != "waiting":
            break
    print(f"Companion site: {publish['state']} {publish['last_error']}")
    print(f"Mailbox:        {relay['state']} {relay['error']}")
    board.call("POST", "auth/logout", {})


if __name__ == "__main__":
    main()
