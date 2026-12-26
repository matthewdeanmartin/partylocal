//! The outbound worker (`spec/04-channels.md#outbound-queue`): one step at a
//! time, network outside the state lock, results committed after. Sign-in
//! steps go first (a person is waiting), then channel checks, a delivery,
//! the bot's poll and publication.
use crate::api::App;
use crate::messages::{
    BrevoSenders, Mention, Mentions, RelayInbox, RemoteAccount, StatusPost, StoredJob,
};
use crate::outbound::{BOT, MAIL};
use miniframework::fetch::{Fetch, Outgoing};
use miniframework::wire::{self, Format};
use miniframework::{wall_ms, ApiError};

const BREVO: &str = "https://api.brevo.com/v3";
const LIMIT: usize = 64 * 1024;

fn wall() -> Option<u64> {
    wall_ms().map(|ms| ms / 1000)
}

fn request(
    fetch: &dyn Fetch,
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Result<Vec<u8>, String> {
    let reply = fetch
        .send(&Outgoing {
            method,
            url,
            headers,
            body,
            limit: LIMIT,
        })
        .map_err(|e| e.to_string())?;
    if (200..300).contains(&reply.status) {
        Ok(reply.body)
    } else {
        // Provider bodies may echo credentials or private message content.
        Err(format!("HTTP {}", reply.status))
    }
}

/// The two HTTPS clients: household CA and public CAs.
pub struct Fetchers<'a> {
    pub household: &'a dyn Fetch,
    pub public: &'a dyn Fetch,
}

impl Fetchers<'_> {
    fn for_trust(&self, trust: &str) -> &dyn Fetch {
        if trust == "household" {
            self.household
        } else {
            self.public
        }
    }
}

impl App {
    /// Records a worker result (commit failures are logged; the next step retries).
    fn record(&self, what: &str, f: impl FnOnce(&mut crate::state::State)) {
        let result = self.mutate(|inner| {
            f(&mut inner.state);
            Ok::<(), ApiError>(())
        });
        if let Err(e) = result {
            log::warn!("worker {what}: {}", e.message);
        }
    }

    /// One unit of outbound work. Returns whether there was any (the caller
    /// sleeps a little when there wasn't). Blocks for HTTP: call it from a
    /// worker thread, never the serving loop.
    pub fn work(&self, f: &Fetchers<'_>) -> bool {
        *self.worker_seen.lock().unwrap_or_else(|e| e.into_inner()) = miniframework::uptime_ms();
        if self.oauth.as_ref().is_some_and(|o| o.run_once()) {
            return true;
        }
        // The rest uses wall-clock times (retries, polls, publication).
        let Some(now) = wall() else { return false };
        self.check_mail(f, now)
            || self.check_bot(f, now)
            || self.deliver_one(f, now)
            || self.poll_bot(f, now)
            || self.poll_relay(f, now)
            || self.publish_once(f, now)
    }

    /// A new Brevo key: find its sender (and so prove it works).
    fn check_mail(&self, f: &Fetchers<'_>, _now: u64) -> bool {
        let Some(m) = self
            .lock()
            .state
            .mail()
            .filter(|m| m.state == "checking")
            .cloned()
        else {
            return false;
        };
        let outcome = request(
            f.public,
            "GET",
            &format!("{BREVO}/senders"),
            &[("api-key", &m.api_key), ("Accept", "application/json")],
            &[],
        )
        .map_err(|e| {
            if e.starts_with("HTTP 401") {
                "Brevo doesn't know that key".to_string()
            } else {
                e
            }
        })
        .and_then(|body| {
            wire::decode::<BrevoSenders>(Format::Json, &body).map_err(|e| e.to_string())
        })
        .and_then(|list| {
            let want = m.sender_email.clone();
            list.senders
                .into_iter()
                .filter(|s| s.active)
                .find(|s| want.is_empty() || s.email.to_lowercase() == want)
                .map(|s| s.email)
                .ok_or_else(|| {
                    if want.is_empty() {
                        "The Brevo account has no verified sender yet (Brevo → Senders)".to_string()
                    } else {
                        format!("{want} isn't a verified sender on that Brevo account")
                    }
                })
        });
        log::info!("mail configuration check: success={}", outcome.is_ok());
        self.record("mail check", |s| {
            if let Some(mm) = s
                .channel_mut(MAIL)
                .mail
                .as_mut()
                .filter(|mm| mm.api_key == m.api_key)
            {
                match outcome {
                    Ok(sender) => {
                        mm.sender_email = sender;
                        mm.state = "ready".into();
                        mm.error.clear();
                    }
                    Err(e) => {
                        mm.state = "failed".into();
                        mm.error = e;
                    }
                }
            }
        });
        true
    }

    /// A new bot token: whose is it?
    fn check_bot(&self, f: &Fetchers<'_>, _now: u64) -> bool {
        let Some(b) = self
            .lock()
            .state
            .bot()
            .filter(|b| b.state == "checking")
            .cloned()
        else {
            return false;
        };
        let auth = format!("Bearer {}", b.token);
        let outcome = request(
            f.for_trust(&b.trust),
            "GET",
            &format!("{}/api/v1/accounts/verify_credentials", b.instance),
            &[("Authorization", &auth), ("Accept", "application/json")],
            &[],
        )
        .and_then(|body| {
            wire::decode::<RemoteAccount>(Format::Json, &body).map_err(|e| e.to_string())
        });
        log::info!("bot configuration check: success={}", outcome.is_ok());
        self.record("bot check", |s| {
            if let Some(bb) = s
                .channel_mut(BOT)
                .bot
                .as_mut()
                .filter(|bb| bb.token == b.token)
            {
                match outcome {
                    Ok(me) => {
                        bb.handle = format!(
                            "@{}@{}",
                            me.username.to_lowercase(),
                            crate::identity::host_of(&bb.instance)
                        );
                        bb.account_id = me.id;
                        bb.state = "ready".into();
                        bb.error.clear();
                    }
                    Err(e) => {
                        bb.state = "failed".into();
                        bb.error = if e.starts_with("HTTP 401") {
                            "The instance didn't accept that token".into()
                        } else {
                            e
                        };
                    }
                }
            }
        });
        true
    }

    /// Sends the next due email or DM.
    fn deliver_one(&self, f: &Fetchers<'_>, now: u64) -> bool {
        let (job, mail, bot) = {
            let inner = self.lock();
            let s = &inner.state;
            let Some(job) = s.next_job(now) else {
                return false;
            };
            if job.kind == "mail" && !s.mail_budget_left(now) {
                return false;
            }
            (job, s.mail().cloned(), s.bot().cloned())
        };
        if !self.lock().state.delivery_allowed(&job) {
            log::warn!(
                "delivery suppressed: id={} access or preferences changed",
                job.id
            );
            self.record("delivery suppressed", |s| {
                if let Some(j) = s.jobs.get_mut(job.id) {
                    j.state = "suppressed".into();
                    j.error = "Delivery suppressed: access or preferences changed".into();
                    j.text.clear();
                    j.thread_parts.clear();
                    j.ics.clear();
                }
            });
            return true;
        }
        log::info!(
            "delivery attempt: id={} kind={} attempt={}",
            job.id,
            job.kind,
            job.attempts + 1
        );
        let result = match job.kind.as_str() {
            "mail" => {
                let m = mail.expect("next_job checks it");
                let body = crate::mail::brevo_body(&m.sender_name, &m.sender_email, &job);
                request(
                    f.public,
                    "POST",
                    &format!("{BREVO}/smtp/email"),
                    &[
                        ("api-key", &m.api_key),
                        ("Content-Type", "application/json"),
                        ("Accept", "application/json"),
                    ],
                    &body,
                )
                .map(|_| (String::new(), true))
            }
            _ => {
                let b = bot.expect("next_job checks it");
                self.post_thread_part(f.for_trust(&b.trust), &b, job.clone())
            }
        };
        if let Err(e) = &result {
            let _ = e;
            log::warn!("delivery failed: id={} kind={}", job.id, job.kind);
        }
        self.record("delivery", |s| match result {
            Ok((remote_id, complete)) => {
                if let Some(j) = s.jobs.get_mut(job.id) {
                    j.remote_id = remote_id;
                    if j.kind != "mail" {
                        j.thread_next += 1;
                    }
                }
                if complete {
                    s.job_done(job.id, Ok(()), now);
                }
            }
            Err(error) => s.job_done(job.id, Err(error), now),
        });
        true
    }

    /// Commit the plan before sending, and one part per worker step. A failed
    /// commit after a remote acceptance retries the same part/idempotency key.
    fn post_thread_part(
        &self,
        fetch: &dyn Fetch,
        bot: &crate::messages::StoredBot,
        mut job: StoredJob,
    ) -> Result<(String, bool), String> {
        let target = format!("{}#{}", bot.instance, bot.account_id);
        if job.thread_parts.is_empty() {
            let (limit, url_length) = status_limits(fetch, &bot.instance)?;
            job.thread_parts = split_thread(
                &job.text,
                if job.kind == "public" { "" } else { &job.to },
                limit,
                url_length,
            )?;
            job.thread_target = target.clone();
            self.mutate(|inner| {
                let saved = inner
                    .state
                    .jobs
                    .get_mut(job.id)
                    .ok_or_else(|| ApiError::not_found("Delivery disappeared"))?;
                saved.thread_parts = job.thread_parts.clone();
                saved.thread_target = target.clone();
                Ok(())
            })
            .map_err(|_| "Could not save the thread plan; nothing posted".to_string())?;
        }
        if job.thread_target != target {
            return Err("Bot account changed; cannot continue this delivery thread".into());
        }
        let index = job.thread_next as usize;
        if index > 0 && job.remote_id.is_empty() {
            return Err("Saved thread is missing its preceding post ID".into());
        }
        let part = job
            .thread_parts
            .get(index)
            .ok_or("Invalid saved thread progress")?;
        let id = post_status(fetch, &bot.instance, &bot.token, &job, part)?;
        Ok((id, index + 1 == job.thread_parts.len()))
    }

    /// The bot's mentions since its cursor, run as commands.
    fn poll_bot(&self, f: &Fetchers<'_>, now: u64) -> bool {
        let Some(b) = self
            .lock()
            .state
            .bot()
            .filter(|b| {
                b.state == "ready"
                    && b.commands
                    && now >= b.last_poll + u64::from(b.poll_secs.max(30))
            })
            .cloned()
        else {
            return false;
        };
        // The first poll only finds where "now" is; later ones page forward.
        let query = if b.cursor.is_empty() {
            "limit=1".to_string()
        } else {
            format!("limit=20&min_id={}", b.cursor)
        };
        let auth = format!("Bearer {}", b.token);
        let outcome = request(
            f.for_trust(&b.trust),
            "GET",
            &format!(
                "{}/api/v1/notifications?types%5B%5D=mention&{query}",
                b.instance
            ),
            &[("Authorization", &auth), ("Accept", "application/json")],
            &[],
        )
        .and_then(|bytes| {
            let mut wrapped = b"{\"items\":".to_vec();
            wrapped.extend_from_slice(&bytes);
            wrapped.push(b'}');
            wire::decode::<Mentions>(Format::Json, &wrapped)
                .map(|m| m.items)
                .map_err(|e| e.to_string())
        });
        log::debug!("bot poll completed: success={}", outcome.is_ok());
        match outcome {
            Ok(batch) => {
                let batch: Vec<Mention> = batch;
                self.record("bot poll", |s| {
                    if s.bot().is_some_and(|bb| bb.token == b.token) {
                        s.take_mentions(batch, now);
                    }
                });
            }
            Err(e) => self.record("bot poll", |s| {
                if let Some(bb) = s.channel_mut(BOT).bot.as_mut() {
                    bb.last_poll = now;
                    bb.error = e;
                }
            }),
        }
        true
    }

    /// The mailbox: hand in answers, collect messages, run them.
    fn poll_relay(&self, f: &Fetchers<'_>, now: u64) -> bool {
        let (relay, sync) = {
            let inner = self.lock();
            let s = &inner.state;
            let Some(r) = s.relay().filter(|_| now >= s.relay_poll.next) else {
                return false;
            };
            (r.clone(), s.relay_sync())
        };
        let outcome = crate::relay::board_token(&relay.key, &relay.box_name)
            .ok_or_else(|| "The box's key is damaged; paste it again".to_string())
            .and_then(|token| {
                let body = wire::to_vec(Format::Json, &sync).map_err(|e| e.to_string())?;
                request(
                    f.public,
                    "POST",
                    &format!("{}/v1/{}/sync", relay.url, relay.box_name),
                    &[
                        ("Authorization", &format!("Bearer {token}")),
                        ("Content-Type", "application/json"),
                        ("Accept", "application/json"),
                    ],
                    &body,
                )
                .map_err(|e| match e.as_str() {
                    "HTTP 401" => "The mailbox doesn't accept this box and key".into(),
                    _ => e,
                })
            })
            .and_then(|bytes| {
                wire::decode::<RelayInbox>(Format::Json, &bytes).map_err(|e| e.to_string())
            });
        // An admin may have changed the settings meanwhile.
        let same = |s: &crate::state::State| {
            s.relay()
                .is_some_and(|r| r.url == relay.url && r.key == relay.key)
        };
        let (error, again) = match outcome {
            Ok(inbox) => {
                let quiet =
                    inbox.messages.is_empty() && sync.results.is_empty() && sync.revoke.is_empty();
                // Most polls find nothing, and must not write to flash.
                let saved = quiet
                    || self
                        .mutate(|inner| {
                            if same(&inner.state) {
                                inner.state.relay_synced(&sync, &inbox.messages, now);
                            }
                            Ok(())
                        })
                        .is_ok();
                if saved {
                    (String::new(), inbox.more || !inbox.messages.is_empty())
                } else {
                    // Nothing was done, so the mailbox will send them again.
                    ("The board couldn't save the answers".into(), false)
                }
            }
            Err(e) => (e, false),
        };
        let mut inner = self.lock();
        if same(&inner.state) {
            let wait = match (again, error.is_empty()) {
                (true, _) => 0,
                (false, true) => u64::from(relay.poll_secs.max(15)),
                (false, false) => u64::from(relay.poll_secs.max(60)),
            };
            inner.state.relay_poll = crate::relay::RelayPoll {
                last: if error.is_empty() {
                    now
                } else {
                    inner.state.relay_poll.last
                },
                next: now + wait,
                error,
            };
        }
        true
    }

    /// Publication, when it's due and something changed.
    fn publish_once(&self, f: &Fetchers<'_>, now: u64) -> bool {
        let due = self.lock().state.publication_due(now);
        let Some((setup, files, changed, removed)) = due else {
            // Nothing to push; note the check so it isn't redone every step.
            let checked = self.lock().state.publish().is_some_and(|p| {
                !p.token.is_empty()
                    && now >= p.last_attempt + u64::from(p.every_minutes.max(10)) * 60
            });
            if checked {
                self.record("publish check", |s| s.publication_checked(now));
            }
            return false;
        };
        let result = crate::publish::push(f.public, &setup, &files, &changed, &removed);
        if let Err(e) = &result {
            let _ = e;
            log::warn!("publication failed");
        }
        self.record("publication", |s| s.publication_done(&files, result, now));
        true
    }
}

/// Posts a direct status (`@handle text`). The Idempotency-Key makes a
/// retry after a timeout a no-op on the instance.
fn post_status(
    fetch: &dyn Fetch,
    instance: &str,
    token: &str,
    job: &StoredJob,
    part: &str,
) -> Result<String, String> {
    let body = wire::to_vec(
        Format::Json,
        &StatusPost {
            status: part.to_string(),
            in_reply_to_id: if job.thread_next == 0 {
                None
            } else {
                Some(job.remote_id.clone())
            },
            visibility: if job.kind == "public" {
                "public"
            } else {
                "direct"
            }
            .into(),
        },
    )
    .map_err(|e| e.to_string())?;
    let auth = format!("Bearer {token}");
    let key = if job.idempotency_key.is_empty() {
        format!("party-{}-{}", job.id, job.created)
    } else {
        job.idempotency_key.clone()
    };
    let key = if job.thread_next == 0 {
        key
    } else {
        format!("{key}-part-{}", job.thread_next)
    };
    request(
        fetch,
        "POST",
        &format!("{instance}/api/v1/statuses"),
        &[
            ("Authorization", &auth),
            ("Content-Type", "application/json"),
            ("Accept", "application/json"),
            ("Idempotency-Key", &key),
        ],
        &body,
    )
    .and_then(|body| {
        let posted = wire::decode::<PostedStatus>(Format::Json, &body)
            .map_err(|_| "Invalid status response from instance".to_string())?;
        if posted.id.is_empty() {
            return Err("Instance returned no status ID; thread cannot continue".into());
        }
        Ok(posted.id)
    })
}

miniframework::message! {
    struct PostedStatus { 1 id: String, }
}

miniframework::message! {
    struct InstanceLimits { 1 configuration: Option<InstanceConfiguration>, }
}
miniframework::message! {
    struct InstanceConfiguration { 1 statuses: Option<StatusLimits>, }
}
miniframework::message! {
    struct StatusLimits { 1 max_characters: u32, 2 characters_reserved_per_url: u32, }
}

fn status_limits(fetch: &dyn Fetch, instance: &str) -> Result<(usize, usize), String> {
    let headers = [("Accept", "application/json")];
    let body = match request(
        fetch,
        "GET",
        &format!("{instance}/api/v2/instance"),
        &headers,
        &[],
    ) {
        Err(error) if error == "HTTP 404" => request(
            fetch,
            "GET",
            &format!("{instance}/api/v1/instance"),
            &headers,
            &[],
        )?,
        result => result?,
    };
    let limits = wire::decode::<InstanceLimits>(Format::Json, &body)
        .ok()
        .and_then(|i| i.configuration)
        .and_then(|c| c.statuses)
        .ok_or("Instance did not provide posting limits; nothing posted")?;
    if limits.max_characters == 0
        || limits.characters_reserved_per_url == 0
        || limits.characters_reserved_per_url > limits.max_characters.min(5000)
    {
        return Err("Instance returned invalid posting limits; nothing posted".into());
    }
    Ok((
        limits.max_characters.min(5000) as usize,
        limits.characters_reserved_per_url as usize,
    ))
}

/// Count plain text conservatively as Unicode scalars (never UTF-8 bytes).
/// Keep URLs whole using the advertised reserved length. Repeat the sole DM
/// recipient on every part, so no continuation accidentally becomes public.
fn split_thread(
    text: &str,
    recipient: &str,
    limit: usize,
    url_length: usize,
) -> Result<Vec<String>, String> {
    let prefix = if recipient.is_empty() {
        String::new()
    } else {
        format!("{recipient} ")
    };
    let text = text.strip_prefix(&prefix).unwrap_or(text);
    let budget = limit
        .checked_sub(prefix.chars().count())
        .filter(|n| *n > 0)
        .ok_or("The recipient mention leaves no room for message text")?;
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut used = 0;
    for word in text.split_whitespace() {
        let url = word.starts_with("https://") || word.starts_with("http://");
        let cost = if url {
            url_length
                + word
                    .chars()
                    .rev()
                    .take_while(|c| ".,!?;:)]}\"\'".contains(*c))
                    .count()
        } else {
            word.chars().count()
        };
        if url && cost > budget {
            return Err("The instance limit cannot fit a URL and recipient".into());
        }
        if !current.is_empty() && used + 1 + cost > budget {
            parts.push(format!("{prefix}{current}"));
            current.clear();
            used = 0;
        }
        if !current.is_empty() {
            current.push(' ');
            used += 1;
        }
        if cost <= budget {
            current.push_str(word);
            used += cost;
        } else {
            // An unusually long unbroken word still must not be truncated.
            for ch in word.chars() {
                if used == budget {
                    parts.push(format!("{prefix}{current}"));
                    current.clear();
                    used = 0;
                }
                current.push(ch);
                used += 1;
            }
        }
    }
    if !current.is_empty() {
        parts.push(format!("{prefix}{current}"));
    }
    if parts.is_empty() {
        return Err("Cannot post an empty message".into());
    }
    if parts.len() > 128 {
        return Err("Message requires more than 128 thread parts".into());
    }
    Ok(parts)
}

#[cfg(test)]
mod thread_tests {
    use super::*;
    #[test]
    fn threads_preserve_long_unicode_text_urls_and_private_recipient() {
        let text = format!(
            "@alice@home.local {} https://party.local/e/123",
            "🦀".repeat(500)
        );
        let parts = split_thread(&text, "@alice@home.local", 140, 23).unwrap();
        assert!(parts.len() > 3);
        assert!(parts
            .iter()
            .all(|p| p.starts_with("@alice@home.local ") && p.chars().count() <= 140));
        assert_eq!(
            parts.iter().map(|p| p.matches('🦀').count()).sum::<usize>(),
            500
        );
        assert!(parts.last().unwrap().ends_with("https://party.local/e/123"));
        let long_url = format!("https://party.local/{}", "x".repeat(400));
        assert_eq!(
            split_thread(&long_url, "", 140, 23).unwrap(),
            vec![long_url]
        );
    }
}
