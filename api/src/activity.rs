//! Transactional board activity. Public posts contain no names, addresses or answers.
use crate::messages::StoredJob;
use crate::state::{State, DISABLED};

impl State {
    pub fn event_activity(&mut self, id: u32, action: &str, now: u64) {
        let Some(e) = self.event(id) else { return };
        if e.status == "draft" || self.bot().is_none() {
            return;
        }
        let public = self.event_access(None, e).see;
        let text = format!(
            "Event E{id}: {} — {action}. {}/e/{id}",
            e.title.replace('@', "＠"),
            self.origin
        );
        let recipients: Vec<u32> = self
            .people
            .iter()
            .filter(|p| p.status != DISABLED && self.event_access(Some(p.id), e).see)
            .map(|p| p.id)
            .collect();
        self.queue_activity(id, 0, public, recipients, text, now);
    }

    pub fn group_activity(&mut self, id: u32, action: &str, now: u64) {
        let Some(g) = self.group(id) else { return };
        if self.bot().is_none() {
            return;
        }
        let public = self.access(None, g).see;
        let text = format!("Group G{id}: {} — {action}.", g.name.replace('@', "＠"));
        let recipients = self
            .people
            .iter()
            .filter(|p| p.status != DISABLED && self.access(Some(p.id), g).see)
            .map(|p| p.id)
            .collect();
        self.queue_activity(0, id, public, recipients, text, now);
    }

    fn queue_activity(
        &mut self,
        event: u32,
        group: u32,
        public: bool,
        recipients: Vec<u32>,
        text: String,
        now: u64,
    ) {
        if public {
            self.enqueue(
                StoredJob {
                    kind: "public".into(),
                    subject: "Board activity".into(),
                    text,
                    event,
                    group,
                    priority: 2,
                    ..Default::default()
                },
                now,
            );
        } else {
            for person in recipients {
                let Some(p) = self.person(person).filter(|p| !p.dm_off) else {
                    continue;
                };
                let Some(identity) = p.identities.first() else {
                    continue;
                };
                self.enqueue(
                    StoredJob {
                        kind: "dm".into(),
                        to: identity.handle.clone(),
                        subject: "Board activity".into(),
                        text: format!("{} {text}", identity.handle),
                        event,
                        group,
                        person,
                        priority: 2,
                        ..Default::default()
                    },
                    now,
                );
            }
        }
    }

    /// Old jobs without scope retain their existing behavior. Scoped jobs cannot
    /// leak an event after a visibility change, unlink, opt-out or member removal.
    pub fn delivery_allowed(&self, job: &StoredJob) -> bool {
        if job.event == 0 && job.group == 0 {
            return true;
        }
        let viewer = if job.kind == "public" {
            None
        } else {
            let Some(p) = self.person(job.person).filter(|p| p.status != DISABLED) else {
                return false;
            };
            if job.kind == "dm" && (p.dm_off || !p.identities.iter().any(|i| i.handle == job.to)) {
                return false;
            }
            if job.kind == "mail" && (p.email_off || p.email != job.to) {
                return false;
            }
            Some(p.id)
        };
        if job.event != 0 {
            self.event(job.event)
                .is_some_and(|e| self.event_access(viewer, e).see && e.status != "draft")
        } else {
            self.group(job.group)
                .is_some_and(|g| self.access(viewer, g).see)
        }
    }
}
