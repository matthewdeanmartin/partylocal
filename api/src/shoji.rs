//! Board-owned views, using the same visibility checks and mutation routes as Club House.
//! Each screen describes one bounded page. No executable or credentials in the document.
use crate::App;
use miniframework::{message, ApiError, Reply, Request};

pub const LINKS: &[(&str, &str)] = &[("admin", "/admin"), ("shoji", "/api/v1/shoji")];

message! {
 pub struct Screen{
  1 schema:String,
  2 heading:String,
  3 account:String,
  4 navigation:Vec<Control>,
  5 controls:Vec<Control>,
 }
}
message! {
 pub struct Control{
  1 kind:String,
  2 label:String,
  3 value:String,
  4 name:String,
  5 options:Vec<String>,
  6 target:String,
  7 method:String,
  8 next:String,
  9 time:u64,
 }
}
fn control(kind: &str, label: &str, value: &str) -> Control {
    Control {
        kind: kind.into(),
        label: label.into(),
        value: value.into(),
        ..Default::default()
    }
}
fn link(label: &str, target: &str) -> Control {
    Control {
        method: "GET".into(),
        target: target.into(),
        ..control("link", label, "")
    }
}
impl Screen {
    fn text(&mut self, label: &str, value: &str) {
        if !value.is_empty() {
            self.controls.push(control("text", label, value));
        }
    }
    fn date(&mut self, label: &str, time: u64) {
        if time > 0 {
            self.controls.push(Control {
                time,
                ..control("date", label, "")
            });
        }
    }
    fn row(&mut self, label: &str, value: &str, time: u64, target: &str) {
        self.controls.push(Control {
            kind: "row".into(),
            value: value.into(),
            time,
            ..link(label, target)
        });
    }
    fn go(&mut self, label: &str, target: &str) {
        self.controls.push(link(label, target));
    }
    fn field(&mut self, kind: &str, key: &str, label: &str, value: &str, options: &[&str]) {
        self.controls.push(Control {
            name: key.into(),
            options: options.iter().map(|o| o.to_string()).collect(),
            ..control(kind, label, value)
        });
    }
    fn submit(&mut self, label: &str, method: &str, target: &str, next: &str) {
        self.controls.push(Control {
            target: target.into(),
            method: method.into(),
            next: next.into(),
            ..control("submit", label, "")
        });
    }
}
impl App {
    pub(crate) fn shoji(
        &self,
        req: &Request<'_>,
        reply: &mut Reply<'_>,
        now: u64,
    ) -> Result<(), ApiError> {
        let viewer = self.viewer(req).map(|c| c.id);
        let signed = || viewer.ok_or_else(|| ApiError::unauthorized("Sign in first"));
        let page = req.param("page").unwrap_or_else(|| "upcoming".into());
        let id = req.param_num::<u32>("id")?.unwrap_or(0);
        let after = req.param_num::<u32>("after")?.unwrap_or(0);
        let group = req.param_num::<u32>("group")?.unwrap_or(0);
        let mut ui = Screen {
            schema: "shoji.ui/1".into(),
            ..Default::default()
        };
        let inner = self.lock();
        let state = &inner.state;
        ui.navigation = vec![
            link("Upcoming", "?page=upcoming"),
            link("Past events", "?page=past"),
            link("Clubs", "?page=clubs"),
        ];
        if let Some(uid) = viewer {
            ui.account = state
                .person(uid)
                .ok_or_else(|| ApiError::unauthorized("Sign in again"))?
                .display_name
                .clone();
            let s = state.summary(uid, now);
            ui.navigation.extend([
                link("My events", "?page=mine"),
                link("My clubs", "?page=joined"),
                link(&format!("Notices ({})", s.unread), "?page=notices"),
                link("Account", "?page=account"),
            ]);
        } else {
            ui.navigation.push(link("Sign in", "?page=account"));
        }
        match page.as_ref() {
            "account" => {
                ui.heading = "Party account".into();
                if viewer.is_some() {
                    ui.text("Signed in", &ui.account.clone());
                    ui.submit("Sign out", "POST", "/api/v1/auth/logout", "?page=upcoming");
                } else {
                    ui.text(
                        "",
                        "Sign in with your existing Party account to RSVP and see private clubs.",
                    );
                    ui.field("text_input", "login", "Display name or email", "", &[]);
                    ui.field("password", "pin", "PIN", "", &[]);
                    ui.submit("Sign in", "POST", "/api/v1/auth/pin", "?page=upcoming");
                }
            }
            "clubs" | "joined" => {
                ui.heading = if page == "joined" {
                    "My clubs"
                } else {
                    "Clubs"
                }
                .into();
                let (groups, next) = state.list_groups(viewer, "", page == "joined", after, 16);
                if viewer.is_some() {
                    ui.go("Create club…", "?page=newclub");
                }
                for g in groups {
                    ui.row(
                        &g.name,
                        &format!(
                            "{} members   ·   {}   ·   {}",
                            g.members,
                            g.visibility,
                            if g.my_status.is_empty() {
                                &g.join
                            } else {
                                &g.my_status
                            }
                        ),
                        0,
                        &format!("?page=club&id={}", g.id),
                    );
                }
                if next != 0 {
                    ui.go("More clubs…", &format!("?page={page}&after={next}"));
                }
            }
            "club" => {
                let g = state.view_group(viewer, id)?;
                ui.heading = g.name;
                ui.text("", &g.about);
                ui.text(
                    "Membership",
                    &format!(
                        "{} members   ·   {}   ·   {}",
                        g.members, g.visibility, g.join
                    ),
                );
                ui.go("Upcoming events", &format!("?page=upcoming&group={id}"));
                ui.go("Past events", &format!("?page=past&group={id}"));
                if g.can_create_events {
                    ui.go("Schedule an event…", &format!("?page=newevent&id={id}"));
                }
                if viewer.is_some() {
                    ui.text("Your status", &g.my_status);
                    ui.text("Role", &g.my_role);
                    if g.my_status == "active" || g.can_manage {
                        ui.go("Members", &format!("?page=members&id={id}"));
                    }
                    if matches!(g.my_status.as_str(), "active" | "requested")
                        && g.my_role != "organizer"
                    {
                        ui.submit(
                            if g.my_status == "active" {
                                "Leave club"
                            } else {
                                "Withdraw request"
                            },
                            "POST",
                            &format!("/api/v1/groups/{id}/leave"),
                            "?page=clubs",
                        );
                    } else if matches!(g.my_status.as_str(), "" | "left")
                        && g.join != "invite"
                        && g.status == "active"
                    {
                        ui.submit(
                            if g.join == "open" {
                                "Join club"
                            } else {
                                "Request membership"
                            },
                            "POST",
                            &format!("/api/v1/groups/{id}/join"),
                            &format!("?page=club&id={id}"),
                        );
                    }
                }
            }
            "members" => {
                ui.heading = "Members".into();
                ui.go("Back to club", &format!("?page=club&id={id}"));
                for m in state.group_members(signed()?, id)? {
                    ui.text(&m.display_name, &format!("{}   ·   {}", m.role, m.status));
                }
            }
            "newclub" => {
                signed()?;
                ui.heading = "Create a club".into();
                ui.field("text_input", "name", "Club name", "", &[]);
                ui.field("multiline", "about", "About", "", &[]);
                ui.field(
                    "choice",
                    "kind",
                    "Type",
                    "club",
                    &["club", "circle", "one-off"],
                );
                ui.field(
                    "choice",
                    "visibility",
                    "Visibility",
                    "private",
                    &["private", "unlisted", "public"],
                );
                ui.field(
                    "choice",
                    "join",
                    "Membership",
                    "invite",
                    &["invite", "approval", "open"],
                );
                ui.submit("Create club", "POST", "/api/v1/groups", "?page=joined");
            }
            "newevent" => {
                signed()?;
                let g = state.view_group(viewer, id)?;
                if !g.can_create_events {
                    return Err(ApiError::new(403, "forbidden", "Cannot create events here"));
                }
                ui.heading = format!("Schedule an event   /   {}", g.name);
                ui.field("text_input", "title", "Event title", "", &[]);
                ui.field(
                    "choice",
                    "kind",
                    "Preset",
                    "generic",
                    &[
                        "generic", "party", "dinner", "potluck", "meeting", "outing", "workday",
                    ],
                );
                ui.field("datetime", "start", "Start", "", &[]);
                ui.field("text_input", "place", "Meeting place", "", &[]);
                ui.field("multiline", "about", "Details", "", &[]);
                ui.field("number", "capacity", "Capacity (0 for unlimited)", "0", &[]);
                ui.field("constant", "visibility", "", "group", &[]);
                ui.field("constant", "status", "", "scheduled", &[]);
                ui.field("constant", "where_kind", "", "place", &[]);
                ui.text(
                    "Audience",
                    "Group members. Scheduling can trigger invitations and reminders.",
                );
                ui.submit(
                    "Schedule event",
                    "POST",
                    &format!("/api/v1/groups/{id}/events"),
                    &format!("?page=upcoming&group={id}"),
                );
            }
            "upcoming" | "past" | "mine" => {
                ui.heading = match page.as_ref() {
                    "past" => "Past events",
                    "mine" => "My upcoming events",
                    _ => "Upcoming events",
                }
                .into();
                if group != 0 {
                    let g = state.view_group(viewer, group)?;
                    ui.heading = format!("{}   /   {}", g.name, ui.heading);
                    ui.go("Back to club", &format!("?page=club&id={group}"));
                }
                if page == "mine" {
                    signed()?;
                }
                let (events, next) = state.list_events(
                    viewer,
                    (group != 0).then_some(group),
                    page == "mine",
                    page == "past",
                    now,
                    after,
                    16,
                );
                if events.is_empty() {
                    ui.text("", "No events on this page.");
                }
                for e in events {
                    let response = if e.my_status.is_empty() {
                        &e.status
                    } else {
                        &e.my_status
                    };
                    ui.row(
                        &e.title,
                        &format!("{}   ·   {} going   ·   {response}", e.group_name, e.heads),
                        e.start,
                        &format!("?page=event&id={}", e.id),
                    );
                }
                if next != 0 {
                    ui.go(
                        "More events…",
                        &format!("?page={page}&group={group}&after={next}"),
                    );
                }
            }
            "event" | "answer" => {
                let v = state.event_view(viewer, id, now)?;
                let e = &v.event;
                ui.heading = e.title.clone();
                ui.date("Starts", e.start);
                ui.date("Ends", e.end);
                ui.text("Place", &e.place);
                ui.text("Address", &e.address);
                ui.text("Hosts", &v.host_names.join(", "));
                ui.text("", &e.about);
                ui.text("Cost", &e.cost);
                ui.text("Link", &e.link);
                ui.text("Status", &e.status);
                ui.date("RSVP by", e.rsvp_by);
                ui.text(
                    "Attendance",
                    &format!(
                        "{} going   ·   {} maybe   ·   {} waitlisted",
                        v.heads, v.maybe, v.waitlist
                    ),
                );
                if let Some(m) = &v.mine {
                    ui.text("Your response", &m.status);
                }
                if page == "event" {
                    if v.can_answer && viewer.is_some() {
                        ui.go("RSVP…", &format!("?page=answer&id={id}"));
                    }
                    if viewer.is_some() {
                        ui.go("Responses", &format!("?page=guests&id={id}"));
                    }
                    ui.go(&v.group_name, &format!("?page=club&id={}", e.group));
                } else {
                    signed()?;
                    if !v.can_answer {
                        return Err(ApiError::new(403, "locked", "RSVPs unavailable"));
                    }
                    let m = v.mine.unwrap_or_default();
                    ui.field(
                        "choice",
                        "status",
                        "Your answer",
                        match m.status.as_str() {
                            "going" | "waitlist" => "going",
                            "no" => "no",
                            _ => "maybe",
                        },
                        &["going", "maybe", "no"],
                    );
                    if e.plus_ones != "none" {
                        ui.field(
                            "number",
                            "plus",
                            "Additional guests",
                            &m.plus.to_string(),
                            &[],
                        );
                    }
                    if e.modules.iter().any(|s| s == "headcount") {
                        ui.field("number", "kids", "Children", &m.kids.to_string(), &[]);
                        ui.field("text_input", "names", "Guest names", &m.names, &[]);
                    }
                    if e.modules.iter().any(|s| s == "diet") {
                        ui.field(
                            "text_input",
                            "diet",
                            if e.diet_prompt.is_empty() {
                                "Dietary needs"
                            } else {
                                &e.diet_prompt
                            },
                            &m.diet,
                            &[],
                        );
                    }
                    for slot in &e.bring {
                        ui.field(
                            "check_id",
                            "bring",
                            &slot.name,
                            &slot.id.to_string(),
                            if m.bring.contains(&slot.id) {
                                &["on"]
                            } else {
                                &[]
                            },
                        );
                    }
                    for option in &e.when {
                        ui.field(
                            "check_id",
                            "when",
                            "Available",
                            &option.id.to_string(),
                            if m.when.contains(&option.id) {
                                &["on"]
                            } else {
                                &[]
                            },
                        );
                        ui.controls.last_mut().unwrap().time = option.start;
                    }
                    for shift in &e.shifts {
                        ui.field(
                            "check_id",
                            "shifts",
                            &shift.name,
                            &shift.id.to_string(),
                            if m.shifts.contains(&shift.id) {
                                &["on"]
                            } else {
                                &[]
                            },
                        );
                    }
                    ui.field("text_input", "note", "Note", &m.note, &[]);
                    ui.field("integer", "rev_seen", "", &e.rev.to_string(), &[]);
                    ui.submit(
                        "Save RSVP",
                        "PUT",
                        &format!("/api/v1/events/{id}/rsvps/me"),
                        &format!("?page=event&id={id}"),
                    );
                }
            }
            "guests" => {
                ui.heading = "Responses".into();
                ui.go("Back to event", &format!("?page=event&id={id}"));
                for m in state.rsvp_list(signed()?, id)? {
                    ui.text(&m.display_name, &m.status);
                }
            }
            "notices" => {
                let uid = signed()?;
                ui.heading = "Notifications".into();
                let notices = state.notices(uid);
                let last = notices.iter().map(|n| n.id).max().unwrap_or(0);
                for n in notices {
                    let label = format!(
                        "{}{}   ·   {}",
                        if n.read { "" } else { "• " },
                        n.kind,
                        n.group_name
                    );
                    if !n.event_status.is_empty() {
                        ui.row(
                            &label,
                            &n.event_title,
                            n.event_start,
                            &format!("?page=event&id={}", n.event),
                        );
                    } else {
                        ui.text(&label, &n.actor_name);
                    }
                }
                if last != 0 {
                    ui.field("integer", "up_to", "", &last.to_string(), &[]);
                    ui.submit(
                        "Mark read",
                        "POST",
                        "/api/v1/notifications/read",
                        "?page=notices",
                    );
                }
            }
            _ => return Err(ApiError::bad_request("Unknown Shoji page")),
        }
        drop(inner);
        reply.header("Cache-Control", "private, no-store".to_string());
        reply.wire(req, &ui);
        Ok(())
    }
}
