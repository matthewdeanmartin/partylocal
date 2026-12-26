//! The outbound channels end to end against a fake HTTP client that plays
//! Brevo, a Mastodon instance and GitHub (Sprints 6-8). Nothing here talks
//! to the network.
use crate::api::App;
use crate::messages::*;
use crate::outbound::{BOT, MAIL, PUBLISH};
use crate::state::Limits;
use crate::work::Fetchers;
use miniframework::fetch::{Fetch, Fetched, Outgoing};
use miniframework::kv::MemKv;
use miniframework::{wall_ms, ApiError};
use std::sync::{Arc, Mutex};

/// A recorded request.
#[derive(Clone, Debug)]
struct Call {
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    body: String,
}

#[derive(Default)]
struct Fake {
    calls: Mutex<Vec<Call>>,
    /// What notifications return next (a JSON array).
    mentions: Mutex<String>,
    /// Brevo answers this status to sends.
    brevo_status: Mutex<u16>,
    /// The data repo's branch exists (after the first push).
    branch: Mutex<bool>,
    status_code: Mutex<u16>,
    unique_status_ids: Mutex<bool>,
    /// What the mailbox hands out next; it repeats what isn't answered.
    mailbox: Mutex<Vec<RelayMessage>>,
    mailbox_status: Mutex<u16>,
}

impl Fake {
    fn new() -> Arc<Self> {
        let f = Self::default();
        *f.mentions.lock().unwrap() = "[]".into();
        *f.brevo_status.lock().unwrap() = 201;
        *f.status_code.lock().unwrap() = 200;
        *f.mailbox_status.lock().unwrap() = 200;
        Arc::new(f)
    }

    fn calls(&self, needle: &str) -> Vec<Call> {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|c| c.url.contains(needle))
            .cloned()
            .collect()
    }
}

impl Fetch for Fake {
    fn get(&self, url: &str, accept: &str, limit: usize) -> std::io::Result<Fetched> {
        self.send(&Outgoing {
            method: "GET",
            url,
            headers: &[("Accept", accept)],
            body: &[],
            limit,
        })
    }

    fn send(&self, r: &Outgoing<'_>) -> std::io::Result<Fetched> {
        self.calls.lock().unwrap().push(Call {
            method: r.method.into(),
            url: r.url.into(),
            headers: r
                .headers
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            body: String::from_utf8_lossy(r.body).into(),
        });
        let ok = |status: u16, body: &str| {
            Ok(Fetched {
                status,
                content_type: "application/json".into(),
                body: body.as_bytes().to_vec(),
            })
        };
        let u = r.url;
        if u.ends_with("/v1/party/sync") {
            let status = *self.mailbox_status.lock().unwrap();
            let sync: RelaySync =
                miniframework::wire::decode(miniframework::wire::Format::Json, r.body).unwrap();
            let mut waiting = self.mailbox.lock().unwrap();
            if status == 200 {
                waiting.retain(|m| {
                    !sync
                        .results
                        .iter()
                        .any(|x| x.person == m.person && x.id == m.id)
                });
            }
            let inbox = RelayInbox {
                messages: waiting.iter().take(sync.limit as usize).cloned().collect(),
                more: waiting.len() > sync.limit as usize,
            };
            let body =
                miniframework::wire::to_vec(miniframework::wire::Format::Json, &inbox).unwrap();
            return ok(status, std::str::from_utf8(&body).unwrap());
        }
        if u.ends_with("/v3/senders") {
            return ok(
                200,
                r#"{"senders":[{"email":"bot@example.com","active":true,"name":"x"}]}"#,
            );
        }
        if u.ends_with("/v3/smtp/email") {
            let s = *self.brevo_status.lock().unwrap();
            return ok(s, r#"{"messageId":"m1"}"#);
        }
        if u.ends_with("/api/v2/instance") {
            return ok(
                200,
                r#"{"configuration":{"statuses":{"max_characters":140,"characters_reserved_per_url":23}}}"#,
            );
        }
        if u.ends_with("/accounts/verify_credentials") {
            return ok(200, r#"{"id":"100","acct":"party","username":"party"}"#);
        }
        if u.contains("/api/v1/notifications") {
            let body = std::mem::replace(&mut *self.mentions.lock().unwrap(), "[]".into());
            return ok(200, &body);
        }
        if u.ends_with("/api/v1/statuses") {
            let id = if *self.unique_status_ids.lock().unwrap() {
                999 + self.calls("/api/v1/statuses").len()
            } else {
                999
            };
            return ok(
                *self.status_code.lock().unwrap(),
                &format!(r#"{{"id":"{id}"}}"#),
            );
        }
        if u.contains("api.github.com") {
            let mut branch = self.branch.lock().unwrap();
            return match (r.method, u) {
                ("GET", u) if u.contains("/git/ref/heads/") => {
                    if *branch {
                        ok(200, r#"{"object":{"sha":"c1"}}"#)
                    } else {
                        ok(404, r#"{"message":"Not Found"}"#)
                    }
                }
                ("GET", u) if u.contains("/git/commits/") => {
                    ok(200, r#"{"sha":"c1","tree":{"sha":"t1"}}"#)
                }
                ("POST", u) if u.ends_with("/git/blobs") => ok(201, r#"{"sha":"b1"}"#),
                ("POST", u) if u.ends_with("/git/trees") => ok(201, r#"{"sha":"t2"}"#),
                ("POST", u) if u.ends_with("/git/commits") => ok(201, r#"{"sha":"c2"}"#),
                ("POST", u) if u.ends_with("/git/refs") => {
                    *branch = true;
                    ok(201, "{}")
                }
                ("PATCH", _) => ok(200, "{}"),
                _ => ok(404, "{}"),
            };
        }
        ok(404, "{}")
    }
}

fn now() -> u64 {
    wall_ms().map_or(0, |ms| ms / 1000)
}

/// Runs the worker until it has nothing to do.
fn drain(app: &App, fake: &Fake) {
    let f = Fetchers {
        household: fake,
        public: fake,
    };
    for _ in 0..50 {
        if !app.work(&f) {
            return;
        }
    }
    panic!("the worker never ran dry");
}

fn edit(app: &App, f: impl FnOnce(&mut crate::state::State)) {
    app.mutate(|inner| {
        f(&mut inner.state);
        Ok::<(), ApiError>(())
    })
    .unwrap();
}

struct World {
    app: App,
    fake: Arc<Fake>,
    dad: u32,
    son: u32,
    group: u32,
}

fn world() -> World {
    let app = App::open(
        Arc::new(MemKv::default()),
        Limits {
            pin_rounds: 2,
            ..Limits::board()
        },
    )
    .unwrap();
    let mut ids = (0, 0, 0);
    edit(&app, |s| {
        let dad = s.setup("Dad", "dad@example.com", "1234", 0).unwrap();
        let son = s.signup("Son", "", "1234", 0).unwrap();
        let g = s
            .create_group(
                dad,
                &GroupInput {
                    name: Some("Family".into()),
                    visibility: Some("public".into()),
                    join: Some("open".into()),
                    ..Default::default()
                },
                0,
            )
            .unwrap();
        s.join_group(son, g, 0).unwrap();
        ids = (dad, son, g);
    });
    World {
        app,
        fake: Fake::new(),
        dad: ids.0,
        son: ids.1,
        group: ids.2,
    }
}

fn event(w: &World, title: &str) -> u32 {
    let mut id = 0;
    edit(&w.app, |s| {
        id = s
            .create_event(
                w.dad,
                w.group,
                &EventInput {
                    title: Some(title.into()),
                    start: Some(now() + 10 * 86_400),
                    place: Some("Riverside Park".into()),
                    address: Some("12 Elm St".into()),
                    where_kind: Some("place".into()),
                    ..Default::default()
                },
                now(),
            )
            .unwrap();
    });
    id
}

#[test]
fn an_email_only_relative_gets_an_invitation_with_a_calendar_invite() {
    let w = world();
    edit(&w.app, |s| {
        s.channel_mut(MAIL).mail = Some(StoredMail {
            api_key: "xkeysib-test1234".into(),
            state: "checking".into(),
            sender_name: "party".into(),
            ..Default::default()
        });
    });
    drain(&w.app, &w.fake);
    assert_eq!(
        w.app.lock().state.mail().unwrap().state,
        "ready",
        "the key was checked"
    );
    assert_eq!(
        w.app.lock().state.mail().unwrap().sender_email,
        "bot@example.com"
    );
    let e = event(&w, "Thanksgiving");
    edit(&w.app, |s| {
        let gran = s
            .add_person(
                w.dad,
                &NewPerson {
                    display_name: "Grandma".into(),
                    email: "gran@example.com".into(),
                    household: 0,
                },
                now(),
            )
            .unwrap();
        s.create_invite(
            w.dad,
            &InviteInput {
                target_kind: "event".into(),
                target: e,
                person: gran,
                ..Default::default()
            },
            now(),
        )
        .unwrap();
    });
    drain(&w.app, &w.fake);
    let sends = w.fake.calls("/smtp/email");
    assert_eq!(
        sends.len(),
        1,
        "one email: the invitation with its calendar entry"
    );
    let body = &sends[0].body;
    assert!(
        body.contains("gran@example.com") && body.contains("Invitation: Thanksgiving"),
        "{body}"
    );
    assert!(
        body.contains(r#""replyTo":{"email":"dad@example.com"}"#),
        "replies reach the host"
    );
    let ics = body
        .split("\"content\":\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let ics = String::from_utf8(decode64(ics)).unwrap();
    assert!(
        ics.contains("METHOD:REQUEST")
            && ics.contains("ATTENDEE;CN=\"Grandma\"")
            && ics.contains("UID:e"),
        "{ics}"
    );
    assert!(sends[0]
        .headers
        .iter()
        .any(|(k, v)| k == "api-key" && v == "xkeysib-test1234"));
    // A cancellation sends a CANCEL.
    edit(&w.app, |s| s.cancel_event(w.dad, e, now()).unwrap());
    drain(&w.app, &w.fake);
    let last = w.fake.calls("/smtp/email").pop().unwrap();
    let ics = last
        .body
        .split("\"content\":\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    assert!(String::from_utf8(decode64(ics))
        .unwrap()
        .contains("METHOD:CANCEL"));
}

fn decode64(s: &str) -> Vec<u8> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        _ => 63,
    };
    let bytes: Vec<u8> = s.bytes().filter(|c| *c != b'=').map(val).collect();
    let mut out = Vec::new();
    for c in bytes.chunks(4) {
        let n = c
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, v)| n | (u32::from(*v) << (18 - 6 * i)));
        out.push((n >> 16) as u8);
        if c.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if c.len() > 3 {
            out.push(n as u8);
        }
    }
    out
}

#[test]
fn failed_sends_back_off_and_retry() {
    let w = world();
    edit(&w.app, |s| {
        s.channel_mut(MAIL).mail = Some(StoredMail {
            api_key: "k".into(),
            sender_email: "bot@example.com".into(),
            state: "ready".into(),
            ..Default::default()
        });
        s.enqueue(
            StoredJob {
                kind: "mail".into(),
                to: "a@example.com".into(),
                subject: "x".into(),
                priority: 1,
                ..Default::default()
            },
            now(),
        );
    });
    *w.fake.brevo_status.lock().unwrap() = 500;
    drain(&w.app, &w.fake);
    let job = w.app.lock().state.jobs[0].clone();
    assert_eq!((job.state.as_str(), job.attempts), ("queued", 1));
    assert!(job.next_at > now() + 60, "waits before trying again");
    assert!(job.error.contains("HTTP 500"));
    // Due again: it goes through.
    *w.fake.brevo_status.lock().unwrap() = 201;
    edit(&w.app, |s| s.jobs.get_mut(job.id).unwrap().next_at = 0);
    drain(&w.app, &w.fake);
    assert_eq!(w.app.lock().state.jobs[0].state, "sent");
}

fn mention(id: &str, acct: &str, account_id: &str, text: &str, visibility: &str) -> String {
    format!(
        r#"{{"id":"{id}","type":"mention","account":{{"id":"{account_id}","acct":"{acct}","username":"x"}},"status":{{"id":"s{id}","content":"<p><span class=\"h-card\"><a>@party</a></span> {text}</p>","visibility":"{visibility}"}}}}"#
    )
}

#[test]
fn the_bot_runs_dm_commands_once_and_answers_privately() {
    let w = world();
    let e = event(&w, "Game night");
    edit(&w.app, |s| {
        s.channel_mut(BOT).bot = Some(StoredBot {
            instance: "https://mastodon.social".into(),
            token: "tok".into(),
            trust: "public".into(),
            state: "checking".into(),
            commands: true,
            poll_secs: 30,
            ..Default::default()
        });
        s.person_mut(w.son)
            .unwrap()
            .identities
            .push(StoredIdentity {
                host: "home.example".into(),
                subject: "5".into(),
                handle: "@son@home.example".into(),
            });
    });
    // The check, then the first poll: it only finds where "now" is.
    *w.fake.mentions.lock().unwrap() = format!(
        "[{}]",
        mention(
            "10",
            "son@home.example",
            "777",
            &format!("going E{e}"),
            "direct"
        )
    );
    drain(&w.app, &w.fake);
    {
        let inner = w.app.lock();
        let b = inner.state.bot().unwrap();
        assert_eq!(
            (b.handle.as_str(), b.cursor.as_str()),
            ("@party@mastodon.social", "10")
        );
        assert!(
            inner.state.rsvp(e, w.son).is_none(),
            "nothing from before runs"
        );
    }
    // A real batch: the son answers by DM, a stranger tries, someone posts publicly.
    *w.fake.mentions.lock().unwrap() = format!(
        "[{},{},{}]",
        mention(
            "12",
            "son@home.example",
            "777",
            &format!("going E{e} +1</p><p>me"),
            "direct"
        ),
        mention(
            "13",
            "stranger@else.example",
            "778",
            &format!("going E{e}"),
            "direct"
        ),
        mention("14", "loud@else.example", "779", "help", "public"),
    );
    edit(&w.app, |s| {
        s.channel_mut(BOT).bot.as_mut().unwrap().last_poll = 0
    });
    drain(&w.app, &w.fake);
    let inner = w.app.lock();
    let r = inner.state.rsvp(e, w.son).expect("the son's DM answered");
    assert_eq!((r.status.as_str(), r.plus), ("going", 1));
    assert_eq!(inner.state.bot().unwrap().cursor, "14");
    drop(inner);
    let posts = w.fake.calls("/api/v1/statuses");
    let to = |who: &str| {
        posts
            .iter()
            .find(|c| c.body.contains(who))
            .unwrap_or_else(|| panic!("no reply to {who}: {posts:?}"))
            .clone()
    };
    let son = to("@son@home.example");
    assert!(
        son.body.contains("\"visibility\":\"direct\""),
        "{}",
        son.body
    );
    assert!(
        son.body.contains("going to E") && son.body.contains("+1"),
        "{}",
        son.body
    );
    assert!(
        posts
            .iter()
            .any(|p| p.body.contains("@son@home.example") && p.body.contains("party ack 12")),
        "ack survives threading"
    );
    assert!(son.headers.iter().any(|(k, _)| k == "Idempotency-Key"));
    assert!(to("@stranger@else.example").body.contains("don't know you"));
    assert!(to("@loud@else.example").body.contains("privately"));
    // The same batch again (a crash before the cursor moved) changes nothing.
    let before = w.fake.calls("/api/v1/statuses").len();
    *w.fake.mentions.lock().unwrap() = format!(
        "[{}]",
        mention(
            "12",
            "son@home.example",
            "777",
            &format!("no E{e}"),
            "direct"
        )
    );
    edit(&w.app, |s| {
        let b = s.channel_mut(BOT).bot.as_mut().unwrap();
        b.last_poll = 0;
        b.cursor = "11".into();
    });
    drain(&w.app, &w.fake);
    assert_eq!(
        w.app.lock().state.rsvp(e, w.son).unwrap().status,
        "going",
        "a processed id never runs twice"
    );
    assert_eq!(w.fake.calls("/api/v1/statuses").len(), before);
}

#[test]
fn dm_notifications_follow_the_persons_settings() {
    let w = world();
    let e = event(&w, "Picnic");
    edit(&w.app, |s| {
        s.channel_mut(BOT).bot = Some(StoredBot {
            instance: "https://mastodon.social".into(),
            token: "tok".into(),
            state: "ready".into(),
            handle: "@party@mastodon.social".into(),
            ..Default::default()
        });
        s.person_mut(w.son)
            .unwrap()
            .identities
            .push(StoredIdentity {
                host: "mastodon.social".into(),
                subject: "5".into(),
                handle: "@son@mastodon.social".into(),
            });
        s.answer(
            w.son,
            e,
            w.son,
            &RsvpInput {
                status: "going".into(),
                rev_seen: 1,
                ..Default::default()
            },
            now(),
        )
        .unwrap();
        s.update_event(
            w.dad,
            e,
            &EventInput {
                start: Some(now() + 11 * 86_400),
                ..Default::default()
            },
            now(),
        )
        .unwrap();
    });
    drain(&w.app, &w.fake);
    let posts: Vec<_> = w
        .fake
        .calls("/api/v1/statuses")
        .into_iter()
        .filter(|c| c.body.contains("\"visibility\":\"direct\""))
        .collect();
    assert_eq!(posts.len(), 1, "{posts:?}");
    assert!(
        posts[0]
            .body
            .contains("@son@mastodon.social Changed: Picnic"),
        "{}",
        posts[0].body
    );
    edit(&w.app, |s| {
        s.person_mut(w.son).unwrap().dm_off = true;
        s.update_event(
            w.dad,
            e,
            &EventInput {
                start: Some(now() + 12 * 86_400),
                ..Default::default()
            },
            now(),
        )
        .unwrap();
    });
    drain(&w.app, &w.fake);
    assert_eq!(
        w.fake
            .calls("/api/v1/statuses")
            .iter()
            .filter(|c| c.body.contains("\"visibility\":\"direct\""))
            .count(),
        1,
        "stop means stop for personal messages"
    );
}

#[test]
fn publication_pushes_public_data_only_and_only_when_it_changed() {
    let w = world();
    let e = event(&w, "Open house");
    edit(&w.app, |s| {
        s.channel_mut(PUBLISH).publish = Some(StoredPublish {
            repo: "ourparty/party-data".into(),
            branch: "main".into(),
            token: "ghp".into(),
            site_url: "https://ourparty.github.io/party-site/".into(),
            every_minutes: 10,
            asked: true,
            ..Default::default()
        });
    });
    drain(&w.app, &w.fake);
    let first = w.fake.calls("api.github.com");
    assert!(
        first
            .iter()
            .any(|c| c.method == "POST" && c.url.ends_with("/git/refs")),
        "the first push makes the branch"
    );
    let blobs: Vec<String> = first
        .iter()
        .filter(|c| c.url.ends_with("/git/blobs"))
        .map(|c| c.body.clone())
        .collect();
    let all = blobs
        .iter()
        .map(|b| {
            String::from_utf8(decode64(
                b.split("\"content\":\"")
                    .nth(1)
                    .unwrap()
                    .split('"')
                    .next()
                    .unwrap(),
            ))
            .unwrap()
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        all.contains("Open house") && all.contains("Riverside Park"),
        "{all}"
    );
    assert!(!all.contains("12 Elm St"), "no addresses: {all}");
    assert!(!all.contains("dad@example.com"), "no emails");
    let commit = first
        .iter()
        .find(|c| c.url.ends_with("/git/commits") && c.method == "POST")
        .unwrap();
    assert!(
        commit.body.contains("\"parents\":[]"),
        "always one commit deep"
    );
    assert_eq!(w.app.lock().state.publish().unwrap().generation, 1);
    // Nothing changed: nothing is pushed, however often it's checked.
    let calls = w.fake.calls("api.github.com").len();
    edit(&w.app, |s| {
        s.channel_mut(PUBLISH)
            .publish
            .as_mut()
            .unwrap()
            .last_attempt = 0
    });
    drain(&w.app, &w.fake);
    assert_eq!(w.fake.calls("api.github.com").len(), calls);
    // A change: only the changed files go up, onto the existing tree.
    edit(&w.app, |s| {
        s.update_event(
            w.dad,
            e,
            &EventInput {
                title: Some("Open house!".into()),
                ..Default::default()
            },
            now(),
        )
        .unwrap();
        s.channel_mut(PUBLISH)
            .publish
            .as_mut()
            .unwrap()
            .last_attempt = 0;
    });
    drain(&w.app, &w.fake);
    let second: Vec<Call> = w
        .fake
        .calls("api.github.com")
        .into_iter()
        .skip(calls)
        .collect();
    let uploaded = second
        .iter()
        .filter(|c| c.url.ends_with("/git/blobs"))
        .count();
    assert!(
        uploaded >= 2 && uploaded < blobs.len(),
        "events, ics and manifest, not everything: {uploaded}"
    );
    assert!(second
        .iter()
        .any(|c| c.url.ends_with("/git/trees") && c.body.contains("\"base_tree\":\"t1\"")));
    assert!(second
        .iter()
        .any(|c| c.method == "PATCH" && c.body.contains("\"force\":true")));
    assert_eq!(w.app.lock().state.publish().unwrap().generation, 2);
    let _ = w.son;
}

#[test]
fn activity_delivery_retries_with_same_key_and_saves_remote_id() {
    let w = world();
    edit(&w.app, |s| {
        s.channel_mut(BOT).bot = Some(StoredBot {
            instance: "https://mastomini.local".into(),
            trust: "household".into(),
            state: "ready".into(),
            ..Default::default()
        });
    });
    let e = event(&w, "Public picnic");
    *w.fake.status_code.lock().unwrap() = 503;
    drain(&w.app, &w.fake);
    assert_eq!(w.fake.calls("/api/v1/statuses").len(), 1);
    edit(&w.app, |s| {
        let job = s.jobs.iter().find(|j| j.event == e).unwrap().id;
        s.jobs.get_mut(job).unwrap().next_at = now();
    });
    *w.fake.status_code.lock().unwrap() = 200;
    drain(&w.app, &w.fake);
    let posts = w.fake.calls("/api/v1/statuses");
    assert_eq!(posts.len(), 2);
    assert!(posts[1].body.contains("\"visibility\":\"public\""));
    let key = |c: &Call| {
        c.headers
            .iter()
            .find(|(k, _)| k == "Idempotency-Key")
            .unwrap()
            .1
            .clone()
    };
    assert_eq!(key(&posts[0]), key(&posts[1]));
    assert!(w
        .app
        .lock()
        .state
        .jobs
        .iter()
        .any(|j| j.event == e && j.remote_id == "999" && j.state == "sent"));
}

#[test]
fn queued_activity_rechecks_visibility_and_private_recipients() {
    let w = world();
    edit(&w.app, |s| {
        s.channel_mut(BOT).bot = Some(StoredBot {
            instance: "https://mastomini.local".into(),
            state: "ready".into(),
            ..Default::default()
        });
        s.person_mut(w.son)
            .unwrap()
            .identities
            .push(StoredIdentity {
                handle: "@son@mastomini.local".into(),
                ..Default::default()
            });
    });
    let e = event(&w, "Private title @outsider@elsewhere");
    edit(&w.app, |s| {
        s.update_event(
            w.dad,
            e,
            &EventInput {
                visibility: Some("invite-only".into()),
                invitees: Some(vec![w.son]),
                ..Default::default()
            },
            now(),
        )
        .unwrap();
    });
    drain(&w.app, &w.fake);
    let posts = w.fake.calls("/api/v1/statuses");
    assert!(!posts.is_empty());
    assert!(posts
        .iter()
        .all(|p| p.body.contains("\"visibility\":\"direct\"")));
    assert!(
        posts
            .iter()
            .all(|p| !p.body.contains("@outsider@elsewhere")),
        "titles cannot inject recipients"
    );
    edit(&w.app, |s| {
        s.event_activity(e, "updated", now());
        s.person_mut(w.son).unwrap().dm_off = true;
    });
    drain(&w.app, &w.fake);
    assert_eq!(w.fake.calls("/api/v1/statuses").len(), posts.len());
}

#[test]
fn mail_budget_does_not_starve_mastodon_and_health_reports_failures() {
    let w = world();
    edit(&w.app, |s| {
        s.channel_mut(MAIL).mail = Some(StoredMail {
            state: "ready".into(),
            day: (now() / 86400) as u32,
            sent: 99999,
            ..Default::default()
        });
        s.channel_mut(BOT).bot = Some(StoredBot {
            instance: "https://mastomini.local".into(),
            state: "ready".into(),
            ..Default::default()
        });
        s.enqueue(
            StoredJob {
                kind: "mail".into(),
                text: "email".into(),
                priority: 1,
                ..Default::default()
            },
            now(),
        );
        s.enqueue(
            StoredJob {
                kind: "dm".into(),
                text: "@son@mastomini.local test".into(),
                priority: 2,
                ..Default::default()
            },
            now(),
        );
        assert_eq!(s.next_job(now()).unwrap().kind, "dm");
        s.channel_mut(BOT).bot.as_mut().unwrap().state = "failed".into();
        assert!(s
            .delivery_checks(now())
            .iter()
            .any(|c| c.id == "delivery.mastodon" && c.status == "fail"));
        assert!(s
            .delivery()
            .iter()
            .any(|j| j.kind == "dm" && j.error.contains("Blocked")));
    });
}

#[test]
fn delivery_health_detects_stalls_poll_failures_and_recovery_without_secrets() {
    let w = world();
    edit(&w.app, |s| {
        s.channel_mut(BOT).bot = Some(StoredBot {
            state: "ready".into(),
            commands: true,
            last_poll: now(),
            error: "SECRET provider payload".into(),
            ..Default::default()
        });
        s.enqueue(
            StoredJob {
                kind: "dm".into(),
                ..Default::default()
            },
            now() - 1801,
        );
        let checks = s.delivery_checks(now());
        assert!(checks
            .iter()
            .any(|c| c.id == "delivery.mastodon" && c.status == "fail"));
        assert!(checks
            .iter()
            .any(|c| c.id == "bot.poll" && c.status == "fail"));
        assert!(checks.iter().all(|c| !c.summary.contains("SECRET")));
        let id = s.jobs.iter().find(|j| j.kind == "dm").unwrap().id;
        s.job_done(id, Ok(()), now());
        s.channel_mut(BOT).bot.as_mut().unwrap().error.clear();
        assert!(s
            .delivery_checks(now())
            .iter()
            .filter(|c| c.id == "delivery.mastodon" || c.id == "bot.poll")
            .all(|c| c.status == "ok"));
    });
}

#[test]
fn publication_health_detects_overdue_checks_and_clears_after_progress() {
    let w = world();
    edit(&w.app, |s| {
        s.channel_mut(PUBLISH).publish = Some(StoredPublish {
            every_minutes: 10,
            last_attempt: now() - 2000,
            ..Default::default()
        });
        assert!(s
            .delivery_checks(now())
            .iter()
            .any(|c| c.id == "publication.last" && c.status == "fail"));
        s.channel_mut(PUBLISH)
            .publish
            .as_mut()
            .unwrap()
            .last_attempt = now();
        assert!(s
            .delivery_checks(now())
            .iter()
            .any(|c| c.id == "publication.last" && c.status == "ok"));
    });
}

#[test]
fn a_partial_thread_survives_reboot_and_manual_retry_without_reposting_root() {
    let kv = Arc::new(MemKv::default());
    let app = App::open(kv.clone(), Limits::board()).unwrap();
    let fake = Fake::new();
    *fake.unique_status_ids.lock().unwrap() = true;
    let text = format!("{}TAIL", "A full message with no lost words. ".repeat(20));
    edit(&app, |s| {
        s.channel_mut(BOT).bot = Some(StoredBot {
            instance: "https://mastomini.local".into(),
            account_id: "100".into(),
            state: "ready".into(),
            ..Default::default()
        });
        s.enqueue(
            StoredJob {
                kind: "public".into(),
                text: text.clone(),
                ..Default::default()
            },
            now(),
        );
    });
    let f = Fetchers {
        household: &*fake,
        public: &*fake,
    };
    assert!(app.work(&f));
    assert_eq!(app.lock().state.jobs[0].thread_next, 1);
    *fake.status_code.lock().unwrap() = 503;
    assert!(app.work(&f));
    assert_eq!(app.lock().state.jobs[0].thread_next, 1);
    drop(app);
    let app = App::open(kv, Limits::board()).unwrap();
    edit(&app, |s| {
        let id = s.jobs[0].id;
        s.jobs.get_mut(id).unwrap().state = "failed".into();
        assert!(s.retry_job(id, now()));
    });
    *fake.status_code.lock().unwrap() = 200;
    drain(&app, &fake);
    let posts = fake.calls("/api/v1/statuses");
    let body = |p: &Call| {
        miniframework::wire::decode::<StatusPost>(
            miniframework::wire::Format::Json,
            p.body.as_bytes(),
        )
        .unwrap()
    };
    assert_eq!(body(&posts[0]).in_reply_to_id, None);
    assert_eq!(body(&posts[1]).in_reply_to_id.as_deref(), Some("1000"));
    assert_eq!(body(&posts[2]).in_reply_to_id.as_deref(), Some("1000"));
    let key = |p: &Call| {
        p.headers
            .iter()
            .find(|(k, _)| k == "Idempotency-Key")
            .unwrap()
            .1
            .clone()
    };
    assert_eq!(key(&posts[1]), key(&posts[2]));
    assert_ne!(key(&posts[0]), key(&posts[2]));
    let sent: Vec<_> = posts
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != 1)
        .map(|(_, p)| body(p))
        .collect();
    assert!(sent
        .iter()
        .all(|p| p.status.chars().count() <= 140 && p.visibility == "public"));
    assert_eq!(
        sent.iter()
            .map(|p| p.status.as_str())
            .collect::<Vec<_>>()
            .join(" "),
        text.trim()
    );
    assert_eq!(app.lock().state.jobs[0].state, "sent");
    assert!(app.lock().state.jobs[0].thread_parts.is_empty());
}

// ---- the mailbox (relay.rs) ---------------------------------------------------------

const BOX_KEY: &str = "0707070707070707070707070707070707070707070707070707070707070707";

fn with_mailbox(w: &World) {
    edit(&w.app, |s| {
        s.channel_mut(PUBLISH).publish = Some(StoredPublish {
            site_url: "https://ourparty.github.io/party-site/".into(),
            ..Default::default()
        });
        s.channel_mut(crate::outbound::RELAY).relay = Some(StoredRelay {
            url: "https://mailbox.example.workers.dev".into(),
            box_name: "party".into(),
            key: BOX_KEY.into(),
            poll_secs: 30,
            ..Default::default()
        });
        for p in [w.dad, w.son] {
            s.personal_link(p, false).unwrap();
        }
    });
}

fn key_of(w: &World, person: u32) -> String {
    w.app
        .lock()
        .state
        .person(person)
        .unwrap()
        .personal_key
        .clone()
}

/// A message signed as the companion site signs it.
fn signed(person: u32, key: &str, id: &str, t: u64, line: &str) -> RelayMessage {
    use hmac::Mac;
    let key: Vec<u8> = (0..64)
        .step_by(2)
        .map(|i| u8::from_str_radix(&key[i..i + 2], 16).unwrap())
        .collect();
    let mut mac = <hmac::Hmac<sha2::Sha256> as Mac>::new_from_slice(&key).unwrap();
    mac.update(format!("party.v1.command\n{person}\n{id}\n{t}\n{line}").as_bytes());
    let mac = crate::state::hex(&mac.finalize().into_bytes());
    RelayMessage {
        seq: 1,
        person: person.to_string(),
        id: id.into(),
        body: format!(r#"{{"v":1,"line":"{line}","t":{t},"mac":"{mac}"}}"#),
    }
}

/// Delivers messages and returns the answers handed in, in order.
fn exchange(w: &World, messages: Vec<RelayMessage>) -> Vec<(String, RelayAnswer)> {
    w.app.lock().state.relay_poll = Default::default();
    let before = w.fake.calls("/sync").len();
    *w.fake.mailbox.lock().unwrap() = messages;
    drain(&w.app, &w.fake);
    assert!(
        w.fake.mailbox.lock().unwrap().is_empty(),
        "everything got an answer"
    );
    w.fake.calls("/sync")[before..]
        .iter()
        .flat_map(|c| {
            let sync: RelaySync =
                miniframework::wire::decode(miniframework::wire::Format::Json, c.body.as_bytes())
                    .unwrap();
            sync.results
        })
        .map(|r| {
            (
                r.status,
                miniframework::wire::decode(miniframework::wire::Format::Json, r.result.as_bytes())
                    .unwrap(),
            )
        })
        .collect()
}

fn answer_of(w: &World, event: u32, person: u32) -> String {
    w.app
        .lock()
        .state
        .rsvp(event, person)
        .map(|r| r.status.clone())
        .unwrap_or_default()
}

#[test]
fn someone_outside_answers_through_the_mailbox_once() {
    let w = world();
    with_mailbox(&w);
    let e = event(&w, "Picnic");
    let m = signed(
        w.son,
        &key_of(&w, w.son),
        "message-000000001",
        now(),
        &format!("rsvp E{e} going"),
    );
    let out = exchange(&w, vec![m.clone()]);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].0, "done");
    assert_eq!((out[0].1.event, out[0].1.answer.as_str()), (e, "going"));
    assert_eq!(answer_of(&w, e, w.son), "going");
    let auth = &w.fake.calls("/sync")[0].headers;
    assert!(auth
        .iter()
        .any(|(k, v)| k == "Authorization"
            && v == "Bearer TEj3fIoUE-s4DmLBCaFzupHExt0MQca189KPr-ccaBQ"));
    // They change their mind at the house; the mailbox then repeats itself.
    edit(&w.app, |s| {
        s.change_answer(w.son, e, |i, _| i.status = "no".into(), now())
            .unwrap();
    });
    let again = exchange(&w, vec![m.clone()]);
    assert_eq!(again, out, "the same answer as the first time");
    // Nor under another spelling of the same person.
    for spelling in [format!("+{}", w.son), format!("0{}", w.son)] {
        let twin = RelayMessage {
            person: spelling,
            ..m.clone()
        };
        assert_eq!(exchange(&w, vec![twin])[0].1.code, "bad_link");
    }
    assert_eq!(answer_of(&w, e, w.son), "no", "and it did not run again");
}

#[test]
fn forged_messages_change_nothing() {
    let w = world();
    with_mailbox(&w);
    let e = event(&w, "Picnic");
    let line = format!("rsvp E{e} going");
    let (son, id, t) = (key_of(&w, w.son), "message-000000001", now());
    let good = signed(w.son, &son, id, t, &line);
    let dad_before = answer_of(&w, e, w.dad);
    let edit_body = |from: &str, to: &str| RelayMessage {
        body: good.body.replace(from, to),
        ..good.clone()
    };
    let forged = vec![
        signed(w.son, &"ab".repeat(32), "message-000000002", t, &line),
        signed(w.dad, &son, "message-000000003", t, &line),
        RelayMessage {
            id: "message-000000004".into(),
            ..good.clone()
        },
        RelayMessage {
            person: w.dad.to_string(),
            ..good.clone()
        },
        RelayMessage {
            id: "message-000000005".into(),
            ..edit_body("going", "no")
        },
        RelayMessage {
            id: "message-000000006".into(),
            body: "hello".into(),
            ..good.clone()
        },
        RelayMessage {
            person: "999".into(),
            ..good.clone()
        },
        RelayMessage {
            person: "+1".into(),
            ..good.clone()
        },
    ];
    let n = forged.len();
    let out = exchange(&w, forged);
    assert_eq!(out.len(), n);
    for (status, a) in &out {
        assert_eq!((status.as_str(), a.code.as_str()), ("refused", "bad_link"));
    }
    assert_eq!(answer_of(&w, e, w.son), "");
    assert_eq!(answer_of(&w, e, w.dad), dad_before);
    // The real one still works.
    assert_eq!(exchange(&w, vec![good])[0].0, "done");
}

#[test]
fn old_early_and_overtaken_commands_are_refused() {
    let w = world();
    with_mailbox(&w);
    let e = event(&w, "Picnic");
    let key = key_of(&w, w.son);
    let code = |id: &str, t: u64, line: &str| {
        exchange(&w, vec![signed(w.son, &key, id, t, line)])[0]
            .1
            .code
            .clone()
    };
    let going = format!("rsvp E{e} going");
    assert_eq!(
        code("message-0000000old", now() - 9 * 86_400, &going),
        "stale"
    );
    assert_eq!(code("message-00000early", now() + 3_600, &going), "clock");
    assert_eq!(
        code("message-0000000new", now(), &format!("rsvp E{e} no")),
        ""
    );
    // Written before the "no", but the mailbox delivered it later.
    assert_eq!(code("message-000000late", now() - 60, &going), "superseded");
    assert_eq!(answer_of(&w, e, w.son), "no");
}

#[test]
fn a_forgotten_message_cannot_run_again() {
    let w = world();
    with_mailbox(&w);
    let e = event(&w, "Picnic");
    let key = key_of(&w, w.son);
    let t = now() - 1_000;
    let first = signed(
        w.son,
        &key,
        "message-0000first",
        t,
        &format!("rsvp E{e} going"),
    );
    assert_eq!(exchange(&w, vec![first.clone()])[0].0, "done");
    // Junk with a huge time must not count: it would lock everyone out.
    let mut junk = signed(w.son, &key, "message-000000junk", now(), "rsvp E1 no");
    junk.body = junk
        .body
        .replace(&format!("\"t\":{}", now()), "\"t\":99999999999");
    exchange(&w, vec![junk]);
    for i in 0..80 {
        let id = format!("message-fill-{i:04}");
        exchange(
            &w,
            vec![signed(w.son, &key, &id, t + 1 + i, "rsvp E999 no")],
        );
    }
    let floor = {
        let inner = w.app.lock();
        let r = inner.state.relay().unwrap();
        assert!(r.done.len() <= 64, "bounded: {}", r.done.len());
        assert!(r.done.iter().all(|d| d.id != first.id), "forgotten");
        r.floor
    };
    assert!((t..now()).contains(&floor), "{floor}");
    edit(&w.app, |s| {
        s.change_answer(w.son, e, |i, _| i.status = "no".into(), now())
            .unwrap();
    });
    assert_eq!(exchange(&w, vec![first])[0].1.code, "stale");
    assert_eq!(answer_of(&w, e, w.son), "no");
    let fresh = signed(
        w.son,
        &key,
        "message-000000fresh",
        now(),
        &format!("rsvp E{e} maybe"),
    );
    assert_eq!(exchange(&w, vec![fresh])[0].0, "done", "others still work");
}

#[test]
fn answers_through_the_mailbox_say_nothing_private() {
    let w = world();
    with_mailbox(&w);
    let secret = event(&w, "Surprise for Son");
    edit(&w.app, |s| {
        s.update_event(
            w.dad,
            secret,
            &EventInput {
                visibility: Some("invite-only".into()),
                ..Default::default()
            },
            now(),
        )
        .unwrap();
    });
    let key = key_of(&w, w.son);
    let lines = [
        format!("rsvp E{secret} going"),
        "rsvp E4242 going".into(),
        "going surprise".into(),
        format!("event E{secret}"),
        "events".into(),
        "newlink".into(),
        format!("rsvp E{secret} going note hi"),
    ];
    let messages = lines
        .iter()
        .enumerate()
        .map(|(i, l)| signed(w.son, &key, &format!("message-private-{i}"), now(), l))
        .collect();
    let codes: Vec<_> = exchange(&w, messages)
        .into_iter()
        .map(|(_, a)| a.code)
        .collect();
    assert_eq!(
        codes[0], codes[1],
        "a hidden event looks like one that doesn't exist"
    );
    assert_eq!(codes[0], "not_found");
    assert!(codes[2..].iter().all(|c| c == "unsupported"), "{codes:?}");
    for c in w.fake.calls("/sync") {
        assert!(
            !c.body.contains("Surprise") && !c.body.contains("Riverside"),
            "{}",
            c.body
        );
    }
}

#[test]
fn an_emailed_link_answers_a_private_event_until_it_is_replaced() {
    let w = world();
    with_mailbox(&w);
    edit(&w.app, |s| {
        s.channel_mut(MAIL).mail = Some(StoredMail {
            api_key: "xkeysib-test1234".into(),
            sender_email: "bot@example.com".into(),
            state: "ready".into(),
            ..Default::default()
        });
    });
    let e = event(&w, "Thanksgiving");
    let mut gran = 0;
    edit(&w.app, |s| {
        s.update_event(
            w.dad,
            e,
            &EventInput {
                visibility: Some("invite-only".into()),
                ..Default::default()
            },
            now(),
        )
        .unwrap();
        gran = s
            .add_person(
                w.dad,
                &NewPerson {
                    display_name: "Grandma".into(),
                    email: "gran@example.com".into(),
                    household: 0,
                },
                now(),
            )
            .unwrap();
        s.create_invite(
            w.dad,
            &InviteInput {
                target_kind: "event".into(),
                target: e,
                person: gran,
                ..Default::default()
            },
            now(),
        )
        .unwrap();
    });
    drain(&w.app, &w.fake);
    let body = w.fake.calls("/smtp/email").pop().unwrap().body;
    let old = key_of(&w, gran);
    let start = format!("https://ourparty.github.io/party-site/#/k/{gran}.{old}.0.");
    let link = &body[body.find(&start).expect(&body)..];
    let link = &link[..link.find("\\n").unwrap()];
    assert!(link.ends_with(&format!("/{e}")), "{link}");
    // She never signed in anywhere, and answers from her own house.
    let line = format!("rsvp E{e} going");
    let first = signed(gran, &old, "message-grandma-01", now() - 5, &line);
    assert_eq!(exchange(&w, vec![first])[0].1.answer, "going");
    // A new link cancels the old one, here and at the mailbox.
    edit(&w.app, |s| {
        s.personal_link(gran, true).unwrap();
    });
    let stolen = signed(
        gran,
        &old,
        "message-grandma-02",
        now(),
        &format!("rsvp E{e} no"),
    );
    assert_eq!(exchange(&w, vec![stolen])[0].1.code, "bad_link");
    assert!(w.fake.calls("/sync").iter().any(|c| c
        .body
        .contains(&format!(r#""person":"{gran}","min_generation":1"#))));
    assert!(w.app.lock().state.relay().unwrap().revoke.is_empty());
}

#[test]
fn polling_an_empty_mailbox_writes_nothing_and_failures_wait() {
    let w = world();
    with_mailbox(&w);
    drain(&w.app, &w.fake);
    let commits = w.app.lock().state.commits;
    for _ in 0..5 {
        w.app.lock().state.relay_poll.next = 0;
        drain(&w.app, &w.fake);
    }
    assert_eq!(w.app.lock().state.commits, commits, "no flash wear");
    assert_eq!(w.fake.calls("/sync").len(), 6);
    *w.fake.mailbox_status.lock().unwrap() = 401;
    w.app.lock().state.relay_poll.next = 0;
    drain(&w.app, &w.fake);
    let poll = w.app.lock().state.relay_poll.clone();
    assert!(poll.error.contains("doesn't accept"), "{}", poll.error);
    assert!(poll.next >= now() + 55, "it doesn't hammer the mailbox");
}

#[test]
fn the_manifest_names_the_mailbox_but_not_its_key() {
    let w = world();
    with_mailbox(&w);
    let files = w.app.lock().state.published_files(1, now());
    let all: String = files
        .iter()
        .map(|f| String::from_utf8_lossy(&f.bytes).into_owned())
        .collect();
    assert!(all.contains("https://mailbox.example.workers.dev"));
    assert!(!all.contains(BOX_KEY) && !all.contains(&key_of(&w, w.son)));
}
