//! Manual reminders use the same inbox/preferences as automatic reminders.
use crate::state::{State, DISABLED};
use miniframework::{message, ApiError};

message! {
    pub struct ReminderResult {
        1 recipients: u32,
        2 queued: u32,
        3 skipped: u32,
        4 dropped: u32,
        5 available_at: u64,
    }
}

impl State {
    fn reminder_recipients(&self, actor: u32, id: u32, now: u64) -> Result<Vec<u32>, ApiError> {
        if now == 0 {
            return Err(ApiError::new(
                503,
                "clock_unset",
                "Wait for the board's clock to synchronize",
            ));
        }
        let (e, access) = self.visible_event(Some(actor), id)?;
        if !access.edit {
            return Err(ApiError::new(
                403,
                "not_allowed",
                "Only hosts and group managers can send reminders",
            ));
        }
        if e.status != "scheduled" || (e.start != 0 && e.effective_end() <= now) {
            return Err(ApiError::new(
                409,
                "not_active",
                "Reminders need an upcoming scheduled event",
            ));
        }
        let mut recipients: Vec<u32> = e
            .invitees
            .iter()
            .copied()
            .chain(self.all_rsvps(id).map(|r| r.person))
            .filter(|p| {
                self.person(*p).is_some_and(|p| p.status != DISABLED)
                    && self.event_access(Some(*p), e).see
                    && self.rsvp(id, *p).is_none_or(|r| r.status != "no")
            })
            .collect();
        recipients.sort_unstable();
        recipients.dedup();
        Ok(recipients)
    }

    pub fn reminder_preview(
        &self,
        actor: u32,
        id: u32,
        now: u64,
    ) -> Result<ReminderResult, ApiError> {
        let recipients = self.reminder_recipients(actor, id, now)?;
        let available_at = self.event(id).map_or(0, |e| {
            if e.last_manual_reminder == 0 {
                0
            } else {
                e.last_manual_reminder + 300
            }
        });
        Ok(ReminderResult {
            recipients: recipients.len() as u32,
            available_at,
            ..Default::default()
        })
    }

    pub fn remind_now(
        &mut self,
        actor: u32,
        id: u32,
        now: u64,
    ) -> Result<ReminderResult, ApiError> {
        let mut result = self.reminder_preview(actor, id, now)?;
        if now < result.available_at {
            return Err(ApiError::new(
                429,
                "reminder_cooldown",
                "Reminders were just sent; wait five minutes before sending again",
            ));
        }
        let recipients = self.reminder_recipients(actor, id, now)?;
        let dropped_before: u32 = self.channels.iter().map(|c| c.dropped).sum();
        for person in recipients {
            let next = self.next_job;
            self.notify(person, "reminder", id, 0, now);
            let queued = self.next_job - next;
            result.queued += queued;
            if queued == 0 {
                result.skipped += 1;
            }
        }
        result.dropped = self.channels.iter().map(|c| c.dropped).sum::<u32>() - dropped_before;
        self.events
            .get_mut(id)
            .expect("validated")
            .last_manual_reminder = now;
        result.available_at = now + 300;
        self.log(actor, "event.remind", format!("event {id}"), now);
        Ok(result)
    }
}
