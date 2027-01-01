//! For admins: who is there, who wants to come in, and from which devices.

use crate::desk::{Desk, Drag as _, Room};
use crate::popup::Choice;
use crate::theme::{BAR, EDGE, Look as _, RADIUS, Type as _};
use crate::trips::labelled;
use crate::ui::*;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_client::link::proto::{Admin, Device, DeviceKind, PersonDevices};
use groschen_model::{Access, format};

const WIDTH: Pixels = px(560.);

pub struct People {
    /// None: not asked yet.
    all: Option<Vec<PersonDevices>>,
    problem: Option<String>,
    open: Option<String>,
    name: Entity<InputState>,
    shown: String,
    asked: bool,
    _sub: Subscription,
}

impl People {
    pub fn new(window: &mut Window, cx: &mut Context<Desk>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx));
        let sub = cx.subscribe_in(&name, window, |this, _, e: &InputEvent, window, cx| match e {
            InputEvent::Blur | InputEvent::PressEnter { .. } => this.take_name(window, cx),
            InputEvent::Focus => cx.notify(),
            _ => {}
        });
        Self { all: None, problem: None, open: None, name, shown: String::new(), asked: false, _sub: sub }
    }

    pub fn is_loaded(&self) -> bool {
        self.all.is_some()
    }
}

fn seen(at: i64, now: i64) -> String {
    let day = |t: i64| chrono::DateTime::from_timestamp(t, 0).unwrap_or_default().with_timezone(&chrono::Local).date_naive();
    match now - at {
        _ if at <= 0 => "Noch nie verbunden".into(),
        s if s < 300 => "Gerade verbunden".into(),
        _ if day(at) == day(now) => "Heute verbunden".into(),
        _ => format!("Zuletzt {}", format::date(day(at))),
    }
}

pub fn device_row(d: &Device, now: i64, cx: &App) -> Div {
    let t = cx.look();
    let second = if d.this { "Dieses Gerät".to_string() } else { seen(d.seen, now) };
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .min_h(px(46.))
        .child(icon(if d.kind == DeviceKind::Phone { "device-mobile" } else { "desktop" }).text_color(t.muted))
        .child(div().flex_1().min_w_0().child(div().truncate().child(d.name.clone())).child(div().small().text_color(t.muted).child(second)))
}

impl Desk {
    /// In seconds; in the preview the evening of its day.
    pub fn now(&self) -> i64 {
        if self.client.is_demo() { self.today().and_hms_opt(18, 0, 0).unwrap_or_default().and_utc().timestamp() } else { chrono::Utc::now().timestamp() }
    }

    /// How many wait to be let in.
    pub fn waiting(&self) -> usize {
        match &self.people.all {
            Some(l) => l.iter().filter(|p| p.person.access == Access::Waiting).count(),
            None => self.state.people.iter().filter(|p| p.access == Access::Waiting).count(),
        }
    }

    /// For the number of those who wait, which admins see all the time.
    pub fn look_for_people(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.me.admin && self.state.online {
            self.load_people(window, cx);
        }
    }

    pub fn load_people(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.people.asked, true) {
            return;
        }
        let client = self.client.clone();
        cx.spawn_in(window, async move |this, cx| {
            let found = client.people().await;
            this.update_in(cx, |this, w, cx| {
                this.people.asked = false;
                match found {
                    Ok(mut l) => {
                        // who waits comes first, who has left last
                        l.sort_by_key(|p| (match p.person.access { Access::Waiting => 0, Access::Active => 1, Access::Blocked => 2 }, p.person.name.to_lowercase()));
                        let first = l.first().map(|p| p.person.id.clone());
                        (this.people.all, this.people.problem) = (Some(l), None);
                        if this.open_person().is_none() && this.room(w) != Room::One {
                            this.show_person(first, w, cx);
                        } else {
                            this.fill_person(w, cx);
                        }
                    }
                    Err(e) => this.people.problem = Some(e.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Something only an admin may do; afterwards everything is shown as it really is.
    pub fn administer(&mut self, a: Admin, done: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn_in(window, async move |this, cx| {
            let r = client.admin(a).await;
            this.update_in(cx, |this, w, cx| {
                match r {
                    Ok(()) if done.is_empty() => {}
                    Ok(()) => this.say(done, cx),
                    Err(e) => {
                        this.say(e.to_string(), cx);
                        this.fill_lists(true, w, cx);
                    }
                }
                this.people.shown.clear();
                this.load_people(w, cx);
            })
            .ok();
        })
        .detach();
    }

    fn open_person(&self) -> Option<&PersonDevices> {
        let id = self.people.open.as_ref()?;
        self.people.all.as_ref()?.iter().find(|p| p.person.id == *id)
    }

    fn show_person(&mut self, id: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.take_name(window, cx);
        self.people.open = id;
        self.people.shown.clear();
        self.fill_person(window, cx);
        cx.notify();
    }

    fn fill_person(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.open_person().map(|p| p.person.name.clone()) else { return };
        if self.people.shown != name {
            self.people.name.update(cx, |i, cx| i.set_value(name.clone(), window, cx));
            self.people.shown = name;
        }
    }

    pub fn take_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.people.name.read(cx).value().trim().to_string();
        let Some(p) = self.open_person().filter(|_| !name.is_empty() && !self.people.shown.is_empty() && name != self.people.shown) else { return };
        let person = p.person.id.clone();
        self.people.shown = name.clone();
        self.administer(Admin::SetPerson { person, name: Some(name), cost_center: None, access: None }, "", window, cx);
    }

    /// Esc while a name is being typed. False when none is.
    pub fn undo_name(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let typing = self.people.name.read(cx).focus_handle(cx).is_focused(window);
        if typing {
            self.people.shown.clear();
            self.fill_person(window, cx);
        }
        typing
    }

    /// Back to the list, where there is no room for both. False when it is shown already.
    pub fn leave_person(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let was = self.people.open.is_some();
        self.show_person(None, window, cx);
        was
    }

    fn invite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (client, company) = (self.client.clone(), self.state.company.clone());
        cx.spawn_in(window, async move |this, cx| {
            let code = client.company_code().await;
            this.update_in(cx, |this, w, cx| match code {
                Ok(c) => this.show_code(if company.is_empty() { "Einladen".into() } else { format!("Zu {company} einladen") }, "Mit Groschen scannen oder den Code schicken. Wer dazukommt, wartet hier auf die Freigabe.", c, None, w, cx),
                Err(e) => this.say(e.to_string(), cx),
            })
            .ok();
        })
        .detach();
    }

    // ---- drawing

    pub fn render_people(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let d = div().flex().flex_1().min_h_0().w_full().bg(t.surface);
        let Some(all) = &self.people.all else {
            let d = d.items_center().justify_center();
            return match &self.people.problem {
                Some(p) => d.flex_col().gap(px(12.)).text_color(t.muted).child(p.clone()).child(button("people-again", Kind::Plain, cx).child("Erneut versuchen").on_click(cx.listener(|this, _, w, cx| {
                    this.people.problem = None;
                    this.load_people(w, cx);
                }))),
                None => d.child(spinner(18., t.muted)),
            };
        };
        let one = self.room(window) == Room::One;
        let count = all.iter().filter(|p| p.person.access == Access::Active).count();
        let rows: Vec<_> = all.iter().enumerate().map(|(i, p)| {
            let (id, active) = (p.person.id.clone(), self.people.open.as_ref() == Some(&p.person.id));
            let waits = p.person.access == Access::Waiting;
            let second = match p.person.access {
                Access::Waiting => "Wartet auf Freigabe".to_string(),
                Access::Blocked => "Gesperrt".into(),
                Access::Active => [p.person.admin.then(|| "Admin".to_string()), self.state.lists.cost_center(&p.person.cost_center)].into_iter().flatten().collect::<Vec<_>>().join(", "),
            };
            div()
                .id(("person", i))
                .relative()
                .flex()
                .flex_col()
                .justify_center()
                .h(px(52.))
                .mx(px(6.))
                .px(px(EDGE - 6.))
                .rounded(px(RADIUS))
                .tab_index(0)
                .focus_visible(|s| s.bg(t.hover))
                .map(|d| if active { d.bg(t.selected) } else { d.hover(|s| s.bg(t.hover)) })
                .when(p.person.access == Access::Blocked, |d| d.text_color(t.muted))
                .child(div().truncate().child(p.person.name.clone()))
                .child(div().flex().items_center().gap(px(6.)).small().text_color(t.muted).pt(px(1.)).when(waits, |d| d.child(dot(t.warn))).child(second))
                .on_click(cx.listener(move |this, _, w, cx| this.show_person(Some(id.clone()), w, cx)))
        }).collect();
        let bar = div()
            .flex()
            .h(px(BAR))
            .flex_shrink_0()
            .items_center()
            .pl(px(EDGE))
            .pr(px(EDGE - 7. + if one { self.cap } else { 0. }))
            .border_b_1()
            .border_color(t.line)
            .child(div().flex_1().h_full().flex().items_center().drag_if(self.side_w > 0.).text_color(t.muted).child(if count == 1 { "1 Person".to_string() } else { format!("{count} Personen") }))
            .child(button("invite", Kind::Quiet, cx).px(px(7.)).child(icon("plus").size(px(14.))).child("Einladen").on_click(cx.listener(|this, _, w, cx| this.invite(w, cx))));
        let list = div().flex().flex_col().h_full().min_w_0().child(bar).child(div().id("people").flex_1().min_h_0().overflow_y_scroll().py(px(6.)).children(rows));
        match self.open_person().cloned().map(|p| self.person_editor(&p, one, window, cx)) {
            Some(e) if one => d.child(e),
            _ if one => d.child(list.flex_1()),
            e => d.child(list.w(px(self.list_width(window))).flex_shrink_0().border_r_1().border_color(t.line)).child(e.unwrap_or_else(|| div().flex_1().h_full().bg(t.canvas))),
        }
    }

    fn person_editor(&self, p: &PersonDevices, one: bool, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let (id, now, name) = (p.person.id.clone(), self.now(), p.person.name.clone());
        let waits = p.person.access == Access::Waiting;
        let (first, last) = self.ends(icon_button("person-close", "x", "Schließen (Esc)", cx).on_click(cx.listener(|this, _, w, cx| this.show_person(None, w, cx))));
        let bar = div()
            .flex()
            .h(px(BAR))
            .flex_shrink_0()
            .items_center()
            .gap(px(8.))
            .pl(px(EDGE))
            .pr(px(EDGE - 7. + self.cap))
            .border_b_1()
            .border_color(t.line)
            .children(first.filter(|_| one).map(|b| b.ml(px(-7.))))
            .child(div().flex_1().min_w_0().h_full().flex().items_center().drag_if(self.side_w > 0.).child(div().min_w_0().truncate().strong().child(name.clone())))
            .children(last.filter(|_| one));
        let devices = div()
            .flex()
            .flex_col()
            .px(px(EDGE))
            .py(px(14.))
            .max_w(WIDTH)
            .child(div().strong().pb(px(4.)).child(if p.devices.len() == 1 { "Gerät" } else { "Geräte" }))
            .when(p.devices.is_empty(), |d| d.child(div().text_color(t.muted).child("Keine Geräte.")))
            .children(p.devices.iter().enumerate().map(|(i, d)| {
                let (device, label) = (d.id.clone(), d.name.clone());
                device_row(d, now, cx).when(!waits && !d.this, |r| {
                    r.child(icon_button(("person-device", i), "trash", "Gerät abmelden", cx).on_click(cx.listener(move |this, _, w, cx| {
                        let device = device.clone();
                        this.confirm(format!("„{label}“ abmelden?"), "Das Gerät zeigt danach keine Belege mehr. Zum Anmelden ist ein neuer Code nötig.", "Abmelden", move |this, w, cx| this.administer(Admin::RemoveDevice { device: device.clone() }, "Gerät abgemeldet", w, cx), w, cx)
                    })))
                })
            }));
        let d = div().flex().flex_col().flex_1().min_w_0().h_full().child(bar);
        if waits {
            let (a, b, c) = (id.clone(), id.clone(), id);
            let buttons = div()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .child(button("accept", Kind::Primary, cx).child("Aufnehmen").on_click(cx.listener(move |this, _, w, cx| this.administer(Admin::Accept { person: a.clone() }, "Aufgenommen", w, cx))))
                .child(button("assign", Kind::Plain, cx).relative().child(self.anchor("assign")).child("Ist schon dabei").tip("Gibt das Gerät einer Person, die es schon gibt").on_click(cx.listener(move |this, _, w, cx| {
                    let known = this.people.all.iter().flatten().filter(|p| p.person.access == Access::Active).map(|p| Choice::new(&p.person.id, &p.person.name)).collect();
                    let waiting = b.clone();
                    this.choose("assign", known, "", false, move |this, v, w, cx| this.administer(Admin::Assign { waiting: waiting.clone(), person: v.into() }, "Gerät zugeordnet", w, cx), w, cx)
                })))
                .child(button("reject", Kind::Quiet, cx).child("Ablehnen").on_click(cx.listener(move |this, _, w, cx| {
                    let person = c.clone();
                    this.confirm(format!("{name} ablehnen?"), "Mit dem Code der Firma lässt sich die Anfrage erneut stellen.", "Ablehnen", move |this, w, cx| this.administer(Admin::Reject { person: person.clone() }, "Abgelehnt", w, cx), w, cx)
                })));
            return d.child(div().flex().flex_col().gap(px(14.)).px(px(EDGE)).pt(px(16.)).pb(px(6.)).max_w(WIDTH).child("Möchte Belege einreichen.").child(buttons)).child(devices);
        }
        let on = self.people.name.read(cx).focus_handle(cx).is_focused(window);
        let (for_cost, cost, who) = (id.clone(), p.person.cost_center.clone(), id.clone());
        let fields = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .px(px(EDGE))
            .py(px(14.))
            .max_w(WIDTH)
            .child(labelled("Name", field_shell("person-name", on, false, cx).child(div().flex_1().min_w_0().child(input(&self.people.name).appearance(false).px_0().body().aria_label("Name"))), cx))
            .child(labelled(
                "Kostenstelle",
                self.select_field(
                    "person-cost",
                    "Kostenstelle",
                    self.state.lists.cost_center(&cost).unwrap_or_default(),
                    true,
                    move |this, w, cx| {
                        let mut c = vec![Choice::new("", "Keine")];
                        c.extend(this.state.lists.cost_centers.iter().filter(|c| !c.retired).map(|c| Choice::new(&c.id, c.label())));
                        let person = for_cost.clone();
                        this.choose("person-cost", c, &cost, false, move |this, v, w, cx| this.administer(Admin::SetPerson { person: person.clone(), name: None, cost_center: Some(v.into()), access: None }, "", w, cx), w, cx)
                    },
                    cx,
                ),
                cx,
            ));
        let lock = if p.person.access == Access::Blocked {
            button("unblock", Kind::Quiet, cx).child(icon("lock-open")).child("Wieder zulassen").on_click(cx.listener(move |this, _, w, cx| this.administer(Admin::SetPerson { person: who.clone(), name: None, cost_center: None, access: Some(Access::Active) }, "", w, cx)))
        } else {
            button("block", Kind::Quiet, cx).child(icon("lock")).child("Sperren").on_click(cx.listener(move |this, _, w, cx| {
                let person = who.clone();
                this.confirm(format!("{name} sperren?"), "Die Geräte haben dann keinen Zugang mehr. Die Belege bleiben.", "Sperren", move |this, w, cx| this.administer(Admin::SetPerson { person: person.clone(), name: None, cost_center: None, access: Some(Access::Blocked) }, "Gesperrt", w, cx), w, cx)
            }))
        };
        d.child(
            div().id("person").flex_1().min_h_0().overflow_y_scroll().child(fields).child(rule(cx)).child(devices).when(id != self.state.me.id, |d| d.child(rule(cx)).child(div().flex().px(px(EDGE - 12.)).py(px(10.)).child(lock))),
        )
    }
}
