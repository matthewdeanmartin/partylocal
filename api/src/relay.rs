//! The mailbox on the internet (`spec/08-relay.md`): people answer from the
//! companion site, and the board collects.
//!
//! The mailbox is the `mailbox` Worker in the microcontroller repository.
//! It can lose, delay or repeat a message, and whoever runs it can read one,
//! so nothing it says is believed: a command counts only if it is signed with
//! the sender's own personal key, which the mailbox never sees.
//!
//! Messages arrive at least once. What was done is remembered in the same
//! commit as its effect, so a repeat gets the first answer again.
use crate::dsl::{parse, Cmd, Ref};
use crate::messages::{
    RelayAnswer, RelayBody, RelayMessage, RelayResult, RelayRevoke, RelaySync, StoredPerson,
    StoredRelay, StoredRelayDone,
};
use crate::state::{State, DISABLED};
use hmac::{Hmac, Mac};
use miniframework::wire::{self, Format};
use sha2::Sha256;

/// Longer than the mailbox holds a message, so none comes back after this.
const KEEP: u64 = 8 * 86_400;
/// How far ahead of the board's clock a sender's may be.
const AHEAD: u64 = 15 * 60;
/// Remembered messages. Beyond this the oldest go, and `floor` rises.
const DONE: usize = 64;
/// Answers handed in, and messages collected, in one sync.
const BATCH: usize = 10;

/// How the last sync went (RAM only: polling must not wear the flash).
#[derive(Clone, Debug, Default)]
pub struct RelayPoll {
    pub last: u64,
    pub next: u64,
    pub error: String,
}

fn hmac(key: &[u8], text: &str) -> Hmac<Sha256> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("any length works");
    mac.update(text.as_bytes());
    mac
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() != 64 || !s.is_ascii() {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

fn base64url(bytes: &[u8]) -> String {
    crate::mail::base64(bytes)
        .trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_")
}

/// What a sender signs. The companion site builds the same text (party-core).
fn signed_text(person: u32, id: &str, t: u64, line: &str) -> String {
    format!("party.v1.command\n{person}\n{id}\n{t}\n{line}")
}

/// The board's token for its box.
pub fn board_token(key: &str, name: &str) -> Option<String> {
    let mac = hmac(&unhex(key)?, &format!("mailbox.v1.board\n{name}"));
    Some(base64url(&mac.finalize().into_bytes()))
}

/// The part of a personal link that lets someone leave a message.
fn sender_token(relay: &StoredRelay, person: u32, generation: u32) -> Option<String> {
    let text = format!(
        "mailbox.v1.send\n{}\n{person}\n{generation}",
        relay.box_name
    );
    let mac = hmac(&unhex(&relay.key)?, &text);
    Some(format!(
        "{generation}.{}",
        base64url(&mac.finalize().into_bytes())
    ))
}

/// A mailbox address: HTTPS, except a test one on this PC.
pub fn clean_url(raw: &str) -> Option<String> {
    let url = raw.trim().trim_end_matches('/').to_lowercase();
    let host = match url.strip_prefix("https://") {
        Some(host) => host,
        None if cfg!(not(target_os = "espidf")) => url.strip_prefix("http://127.0.0.1:")?,
        None => return None,
    };
    (!host.is_empty() && !host.contains(['/', ' ', '"', '?', '#'])).then_some(url)
}

pub fn valid_box(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn valid_key(key: &str) -> bool {
    unhex(key).is_some()
}

fn refusal(code: &str) -> RelayAnswer {
    RelayAnswer {
        v: 1,
        code: code.into(),
        ..Default::default()
    }
}

/// What one message came to.
struct Outcome {
    /// When the sender signed it; 0 if that can't be trusted.
    at: u64,
    event: u32,
    ok: bool,
    answer: RelayAnswer,
}

impl Outcome {
    fn refused(code: &str) -> Self {
        Self {
            at: 0,
            event: 0,
            ok: false,
            answer: refusal(code),
        }
    }
}

impl State {
    pub fn relay(&self) -> Option<&StoredRelay> {
        self.channels
            .get(crate::outbound::RELAY)
            .and_then(|c| c.relay.as_ref())
    }

    fn relay_mut(&mut self) -> Option<&mut StoredRelay> {
        // Look first: `channel_mut` would mark the row changed.
        self.relay()?;
        self.channel_mut(crate::outbound::RELAY).relay.as_mut()
    }

    /// The person's link for the companion site, or "" without a key or site.
    pub fn link_of(&self, p: &StoredPerson) -> String {
        let site = self.publish().map_or("", |x| x.site_url.as_str());
        if site.is_empty() || p.personal_key.is_empty() {
            return String::new();
        }
        let token = self
            .relay()
            .and_then(|r| sender_token(r, p.id, p.relay_gen))
            .map(|t| format!(".{t}"))
            .unwrap_or_default();
        format!(
            "{}/#/k/{}.{}{token}",
            site.trim_end_matches('/'),
            p.id,
            p.personal_key
        )
    }

    /// Makes the mailbox refuse the person's older links.
    pub fn revoke_relay_links(&mut self, person: u32) {
        let Ok(p) = self.person_mut(person) else {
            return;
        };
        p.relay_gen += 1;
        let min_generation = p.relay_gen;
        if let Some(r) = self.relay_mut() {
            r.revoke.retain(|x| x.person != person.to_string());
            r.revoke.push(RelayRevoke {
                person: person.to_string(),
                min_generation,
            });
        }
    }

    /// The next sync: answers not handed in yet, links to cancel, and room
    /// for more messages.
    pub fn relay_sync(&self) -> RelaySync {
        let Some(r) = self.relay() else {
            return RelaySync::default();
        };
        RelaySync {
            results: r
                .done
                .iter()
                .filter(|d| !d.sent)
                .take(BATCH)
                .map(|d| RelayResult {
                    person: d.person.clone(),
                    id: d.id.clone(),
                    status: if d.ok { "done" } else { "refused" }.into(),
                    result: d.result.clone(),
                })
                .collect(),
            revoke: r.revoke.iter().take(BATCH).cloned().collect(),
            after: 0,
            limit: BATCH as u32,
        }
    }

    /// A sync worked: `sent` is delivered, and `messages` are new or repeated.
    pub fn relay_synced(&mut self, sent: &RelaySync, messages: &[RelayMessage], now: u64) {
        let Some(r) = self.relay_mut() else { return };
        for s in &sent.results {
            if let Some(d) = r
                .done
                .iter_mut()
                .find(|d| d.person == s.person && d.id == s.id)
            {
                d.sent = true;
            }
        }
        r.revoke.retain(|x| !sent.revoke.contains(x));
        for m in messages {
            self.take_relay_message(m, now);
        }
        self.trim_relay(now);
    }

    fn take_relay_message(&mut self, m: &RelayMessage, now: u64) {
        let Some(r) = self.relay_mut() else { return };
        if let Some(d) = r
            .done
            .iter_mut()
            .find(|d| d.person == m.person && d.id == m.id)
        {
            // Done already, but the answer didn't arrive. Hand it in again.
            d.sent = false;
            return;
        }
        let out = self.run_relay_message(m, now);
        log::info!("relay message: ok={} code={}", out.ok, out.answer.code);
        let result = wire::to_vec(Format::Json, &out.answer)
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_default();
        let Some(r) = self.relay_mut() else { return };
        r.done.push(StoredRelayDone {
            person: m.person.clone(),
            id: m.id.clone(),
            at: out.at,
            event: out.event,
            ok: out.ok,
            result,
            sent: false,
        });
    }

    fn run_relay_message(&mut self, m: &RelayMessage, now: u64) -> Outcome {
        // One answer for every kind of stranger.
        let stranger = || Outcome::refused("bad_link");
        // "+2" and "02" also parse as 2, and would slip past the check for repeats.
        let id = m
            .person
            .parse::<u32>()
            .ok()
            .filter(|id| id.to_string() == m.person);
        let Some(p) = id.and_then(|id| self.person(id)) else {
            return stranger();
        };
        let (me, active) = (p.id, p.status != DISABLED);
        let Some(key) = unhex(&p.personal_key).filter(|_| active) else {
            return stranger();
        };
        let Ok(body) = wire::decode::<RelayBody>(Format::Json, m.body.as_bytes()) else {
            return stranger();
        };
        let text = signed_text(me, &m.id, body.t, &body.line);
        let signed =
            unhex(&body.mac).is_some_and(|mac| hmac(&key, &text).verify_slice(&mac).is_ok());
        if body.v != 1 || !signed {
            return stranger();
        }
        // From here on it is really them, so the time can be trusted too.
        let floor = self.relay().map_or(0, |r| r.floor);
        if body.t > now + AHEAD {
            return Outcome::refused("clock");
        }
        if body.t <= floor || body.t + KEEP < now {
            return Outcome::refused("stale");
        }
        let refused = |event, code: &str| Outcome {
            at: body.t,
            event,
            ok: false,
            answer: refusal(code),
        };
        // Only answers, and only by number: a name would have to be looked up
        // among private events, and the reply is readable at the mailbox.
        let Ok(Cmd::Rsvp {
            event: Ref::Id(event),
            status,
            plus,
            kids: None,
            note,
        }) = parse(&body.line)
        else {
            return refused(0, "unsupported");
        };
        if !note.is_empty() {
            return refused(event, "unsupported");
        }
        let newer = self.relay().is_some_and(|r| {
            r.done
                .iter()
                .any(|d| d.ok && d.person == m.person && d.event == event && d.at > body.t)
        });
        if newer {
            return refused(event, "superseded");
        }
        match self.change_answer(
            me,
            event,
            |input, _| {
                input.status = status;
                if plus.is_some() {
                    input.plus = plus;
                }
            },
            now,
        ) {
            Ok(r) => Outcome {
                at: body.t,
                event,
                ok: true,
                answer: RelayAnswer {
                    v: 1,
                    event,
                    answer: r.status,
                    plus: r.plus,
                    code: String::new(),
                },
            },
            // The code only: a message could name something private.
            Err(e) => refused(event, e.code),
        }
    }

    /// Forgets what can't come back, and the oldest beyond [`DONE`].
    fn trim_relay(&mut self, now: u64) {
        let Some(r) = self.relay_mut() else { return };
        r.done
            .retain(|d| !d.sent || d.at == 0 || d.at + KEEP >= now);
        while r.done.len() > DONE {
            // Refused strangers first; then the oldest signed one.
            let Some(i) = (0..r.done.len())
                .filter(|&i| r.done[i].sent)
                .min_by_key(|&i| r.done[i].at)
            else {
                return;
            };
            let gone = r.done.remove(i);
            // Nothing signed before it can be told from a repeat any more.
            r.floor = r.floor.max(gone.at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";

    #[test]
    fn a_signature_matches_the_companion_sites() {
        // The same vector is in ui/projects/party-core/src/relay.test.ts.
        let text = signed_text(12, "0123456789abcdef", 1_800_000_000, "rsvp E7 going");
        let mac = hmac(&unhex(KEY).unwrap(), &text).finalize().into_bytes();
        assert_eq!(crate::state::hex(&mac), VECTOR);
    }
    const VECTOR: &str = "39c7bf378377fc41f3eb64613db9d29d73120d8667e78a2de56a364bde62aa1b";

    #[test]
    fn tokens_match_the_mailboxs_vectors() {
        // microcontroller/apps/mailbox/test/auth.spec.ts
        let key = &"07".repeat(32);
        assert_eq!(
            board_token(key, "party").as_deref(),
            Some("TEj3fIoUE-s4DmLBCaFzupHExt0MQca189KPr-ccaBQ")
        );
        let relay = StoredRelay {
            key: key.clone(),
            box_name: "party".into(),
            ..Default::default()
        };
        assert_eq!(
            sender_token(&relay, 12, 3).as_deref(),
            Some("3.3ln89KPGyYojfBXZMwddIouBEafGgn104mZzP4HOEz0")
        );
    }

    #[test]
    fn setup_values_are_checked() {
        assert_eq!(
            clean_url(" https://Mailbox.example.workers.dev/ ").as_deref(),
            Some("https://mailbox.example.workers.dev")
        );
        for bad in [
            "",
            "mailbox.example.dev",
            "http://mailbox.example.dev",
            "https://",
            "https://a.dev/path",
        ] {
            assert_eq!(clean_url(bad), None, "{bad}");
        }
        assert!(valid_box("party") && !valid_box("") && !valid_box("a b"));
        assert!(valid_key(KEY) && !valid_key("short") && !valid_key(&"é".repeat(32)));
    }
}
