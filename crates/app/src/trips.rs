//! Trips: when and where, which meals somebody else has paid for, and what the person gets back. What that is, the
//! model works out.

use crate::compose::Purpose;
use crate::coin::{Face, coins};
use crate::desk::Desk;
use crate::fields::{LABEL, parse_date, plain, ruling};
use crate::popup::Choice;
use crate::theme::{BAR, CONTROL, EDGE, Look as _, Type as _};
use crate::ui::*;
use chrono::{Days, NaiveDate, NaiveDateTime, NaiveTime};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_model::allowance::{Class, AllowanceDay};
use groschen_model::settlement::{Settlement, settlements};
use groschen_model::{Action, Change, Day, Receipt, Status, Trip, format, new_id, overview, rates};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Typed {
    Title,
    Place,
    StartDay,
    StartTime,
    EndDay,
    EndTime,
}

/// Lines stay readable in a large window.
const WIDTH: Pixels = px(760.);

const TYPED: [Typed; 6] = [Typed::Title, Typed::Place, Typed::StartDay, Typed::StartTime, Typed::EndDay, Typed::EndTime];

pub struct TripForm {
    /// The one shown.
    pub open: Option<String>,
    inputs: BTreeMap<Typed, Entity<InputState>>,
    shown: BTreeMap<Typed, String>,
    wrong: Option<(Typed, &'static str)>,
    answer: Entity<InputState>,
    _subs: Vec<Subscription>,
}

/// "8", "8:30", "830", "08.30", "8 Uhr".
fn parse_time(text: &str) -> Option<NaiveTime> {
    let t = text.trim().to_lowercase();
    let t = t.trim_end_matches("uhr").trim_end();
    let (h, m) = match t.split_once([':', '.']) {
        Some((h, m)) => (h, m),
        None if t.len() > 2 && t.is_ascii() => t.split_at(t.len() - 2),
        None => (t, "0"),
    };
    let digits = |s: &str| !s.is_empty() && s.len() <= 2 && s.chars().all(|c| c.is_ascii_digit());
    if !digits(h) || !digits(m) {
        return None;
    }
    NaiveTime::from_hms_opt(h.parse().ok()?, m.parse().ok()?, 0)
}

fn written(t: &Trip, f: Typed) -> String {
    match f {
        Typed::Title => t.title.clone(),
        Typed::Place => t.place.clone(),
        Typed::StartDay => format::date(t.start.date()),
        Typed::EndDay => format::date(t.end.date()),
        Typed::StartTime => t.start.format("%H:%M").to_string(),
        Typed::EndTime => t.end.format("%H:%M").to_string(),
    }
}

/// A later beginning takes the end along, so that there is never a moment in which nothing fits.
fn moved(t: &mut Trip, start: NaiveDateTime) {
    let long = t.end - t.start;
    t.start = start;
    if t.end <= start {
        t.end = start + long;
    }
}

/// "12. bis 14. Januar 2027"
pub fn span(t: &Trip) -> String {
    let (a, b) = (t.start.date(), t.end.date());
    use chrono::Datelike as _;
    let month = |d: NaiveDate| format::MONTHS[d.month0() as usize];
    if a == b {
        format!("{}. {} {}", a.day(), month(a), a.year())
    } else if (a.year(), a.month()) == (b.year(), b.month()) {
        format!("{}. bis {}. {} {}", a.day(), b.day(), month(b), b.year())
    } else if a.year() == b.year() {
        format!("{}. {} bis {}. {} {}", a.day(), month(a), b.day(), month(b), b.year())
    } else {
        format!("{}. {} {} bis {}. {} {}", a.day(), month(a), a.year(), b.day(), month(b), b.year())
    }
}

impl TripForm {
    pub fn new(window: &mut Window, cx: &mut Context<Desk>) -> Self {
        let mut subs = vec![];
        let inputs = TYPED
            .into_iter()
            .map(|f| {
                let i = cx.new(|cx| {
                    InputState::new(window, cx).placeholder(match f {
                        Typed::Title => "Messe, Kundenbesuch",
                        Typed::Place => "Ort",
                        _ => "",
                    })
                });
                subs.push(cx.subscribe_in(&i, window, move |this, _, e: &InputEvent, window, cx| match e {
                    InputEvent::Blur => this.take_trip(window, cx),
                    InputEvent::PressEnter { secondary: false, .. } => {
                        this.take_trip(window, cx);
                        window.focus_next(cx);
                    }
                    InputEvent::Change if this.trips.wrong.is_some_and(|w| w.0 == f) => {
                        this.trips.wrong = None;
                        cx.notify();
                    }
                    InputEvent::Focus => cx.notify(),
                    _ => {}
                }));
                (f, i)
            })
            .collect();
        let answer = cx.new(|cx| InputState::new(window, cx).placeholder("Antwort"));
        subs.push(cx.subscribe_in(&answer, window, |this, _, e: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = e {
                this.answer_trip(window, cx);
            }
        }));
        Self { open: None, inputs, shown: BTreeMap::new(), wrong: None, answer, _subs: subs }
    }
}

impl Desk {
    pub fn open_trip(&self) -> Option<&Trip> {
        self.trips.open.as_ref().and_then(|t| self.state.trip(t))
    }

    fn may_edit_trip(&self, t: &Trip) -> bool {
        !t.status.is_settled() && (t.status != Status::Checked || self.state.me.admin)
    }

    pub fn show_trip(&mut self, id: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.take_trip(window, cx);
        self.trips.open = id;
        (self.trips.shown, self.trips.wrong) = (BTreeMap::new(), None);
        self.trips.answer.update(cx, |i, cx| i.set_value("", window, cx));
        self.fill_trip(window, cx);
        cx.notify();
    }

    /// Like [`Desk::fill_form`]: leaves alone what is just being typed.
    pub fn fill_trip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = self.open_trip().cloned() else { return };
        for f in TYPED {
            let new = written(&t, f);
            let i = self.trips.inputs[&f].clone();
            let now = i.read(cx).value().to_string();
            let typed = self.trips.shown.get(&f).is_some_and(|s| *s != now);
            if !typed && now != new {
                i.update(cx, |i, cx| i.set_value(new.clone(), window, cx));
            }
            if !typed {
                self.trips.shown.insert(f, new);
            }
        }
    }

    /// Everything typed that differs becomes one change.
    pub fn take_trip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(old) = self.open_trip().cloned().filter(|t| self.may_edit_trip(t)) else { return };
        let (mut t, today) = (old, self.today());
        let text = |f: Typed| self.trips.inputs[&f].read(cx).value().trim().to_string();
        let changed: Vec<(Typed, String)> = TYPED.into_iter().map(|f| (f, text(f))).filter(|(f, v)| self.trips.shown.get(f).is_some_and(|s| s != v)).collect();
        if changed.is_empty() {
            return;
        }
        let (mut start, mut end) = ((t.start.date(), t.start.time()), (t.end.date(), t.end.time()));
        for (f, v) in &changed {
            let day = || parse_date(v, today).ok_or("Das ist kein Datum.");
            let time = || parse_time(v).ok_or("Das ist keine Uhrzeit.");
            let done = match f {
                Typed::Title => {
                    t.title = v.clone();
                    Ok(())
                }
                Typed::Place => {
                    t.place = v.clone();
                    Ok(())
                }
                Typed::StartDay => day().map(|d| start.0 = d),
                Typed::EndDay => day().map(|d| end.0 = d),
                Typed::StartTime => time().map(|d| start.1 = d),
                Typed::EndTime => time().map(|d| end.1 = d),
            };
            if let Err(e) = done {
                self.trips.wrong = Some((*f, e));
                return cx.notify();
            }
        }
        t.end = end.0.and_time(end.1);
        let begins = start.0.and_time(start.1);
        if begins != t.start {
            moved(&mut t, begins);
        }
        if t.end < t.start {
            self.trips.wrong = Some((Typed::EndDay, "Das Ende liegt vor dem Beginn."));
            return cx.notify();
        }
        self.trips.wrong = None;
        self.trips.shown = TYPED.into_iter().map(|f| (f, text(f))).collect();
        self.put_trip(t, window, cx);
    }

    fn put_trip(&mut self, mut t: Trip, window: &mut Window, cx: &mut Context<Self>) {
        // what was noted for days that no longer belong to it
        let (a, b) = (t.start.date(), t.end.date());
        t.days.retain(|d| (a..=b).contains(&d.date) && *d != Day { date: d.date, ..Default::default() });
        t.days.sort_by_key(|d| d.date);
        self.act(Action::PutTrip(t), cx);
        self.refresh(window, cx);
    }

    pub fn new_trip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = |h| self.today().and_hms_opt(h, 0, 0).unwrap_or_default();
        let t = Trip { id: new_id(), person: self.state.me.id.clone(), start: at(8), end: at(18), cost_center: self.state.me.cost_center.clone(), created: chrono::Utc::now().timestamp(), ..Default::default() };
        let id = t.id.clone();
        if self.act(Action::PutTrip(t), cx) {
            self.refresh(window, cx);
            self.show_trip(Some(id), window, cx);
            let i = self.trips.inputs[&Typed::Title].clone();
            i.update(cx, |i, cx| i.focus(window, cx));
        }
    }

    fn day_of_trip(&mut self, date: NaiveDate, change: impl FnOnce(&mut Day), window: &mut Window, cx: &mut Context<Self>) {
        self.take_trip(window, cx);
        let Some(mut t) = self.open_trip().cloned() else { return };
        match t.days.iter_mut().find(|d| d.date == date) {
            Some(d) => change(d),
            None => {
                let mut d = Day { date, ..Default::default() };
                change(&mut d);
                t.days.push(d);
            }
        }
        self.put_trip(t, window, cx);
    }

    fn answer_trip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.trips.answer.read(cx).value().trim().to_string();
        let Some(trip) = self.trips.open.clone().filter(|_| !text.is_empty()) else { return };
        if self.act(Action::AnswerTrip { trip, text }, cx) {
            self.trips.answer.update(cx, |i, cx| i.set_value("", window, cx));
            self.refresh(window, cx);
        }
    }

    /// With all trips of the person, because a day is only paid once.
    fn settle(&self, t: &Trip) -> Settlement {
        let s = &self.state;
        let trips: Vec<&Trip> = s.trips.iter().filter(|o| o.person == t.person && o.deleted.is_none()).collect();
        let receipts: Vec<&Receipt> = s.receipts.iter().filter(|r| r.person == t.person).collect();
        settlements(&trips, &receipts, &s.rates, &s.lists).into_iter().find(|x| x.trip == t.id).unwrap_or_default()
    }

    // ---- choosing

    fn choose_trip_value(&mut self, which: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        self.take_trip(window, cx);
        let Some(t) = self.open_trip().cloned() else { return };
        let s = self.state.clone();
        let none = |mut v: Vec<Choice>, has: bool| {
            if has {
                v.insert(0, Choice::new("", "Keine Angabe"));
            }
            v
        };
        let (choices, now, free) = match which {
            "trip-rate" => (self.places(t.start.date()), t.rate.clone(), false),
            "trip-project" => (none(s.lists.projects.iter().filter(|p| !p.retired || p.name == t.project).map(|p| Choice::new(&p.name, &p.name)).collect(), !t.project.is_empty()), t.project.clone(), true),
            _ => (none(s.lists.cost_centers.iter().filter(|c| !c.retired || c.id == t.cost_center).map(|c| Choice::new(&c.id, c.label())).collect(), !t.cost_center.is_empty()), t.cost_center.clone(), false),
        };
        self.choose(
            which,
            choices,
            &now,
            free,
            move |this, v, w, cx| {
                let Some(mut t) = this.open_trip().cloned() else { return };
                match which {
                    "trip-rate" => t.rate = v.into(),
                    "trip-project" => t.project = v.into(),
                    _ => t.cost_center = v.into(),
                }
                this.put_trip(t, w, cx);
            },
            window,
            cx,
        );
    }

    fn places(&self, on: NaiveDate) -> Vec<Choice> {
        rates::places(&self.state.rates, on).into_iter().map(|p| Choice::new(p.id, p.name)).collect()
    }

    fn choose_place_of_day(&mut self, date: NaiveDate, window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = self.open_trip().cloned() else { return };
        let now = t.days.iter().find(|d| d.date == date).and_then(|d| d.rate.clone()).unwrap_or(t.rate.clone());
        let usual = t.rate.clone();
        self.choose(format!("trip-place-{date}"), self.places(date), &now, false, move |this, v, w, cx| {
            let rate = (v != usual).then(|| v.to_string());
            this.day_of_trip(date, |d| d.rate = rate, w, cx);
        }, window, cx);
    }

    /// Receipts that are not part of a trip yet, those from its days first.
    fn add_to_trip(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = self.open_trip().cloned() else { return };
        let mut free: Vec<&Receipt> = self.state.receipts.iter().filter(|r| r.person == t.person && r.fields.trip.is_empty() && self.may_edit(r)).collect();
        if free.is_empty() {
            return self.say("Alle offenen Belege gehören schon zu einer Reise.", cx);
        }
        let days = t.start.date()..=t.end.date();
        free.sort_by_key(|r| (!days.contains(&overview::day_of(r)), std::cmp::Reverse(overview::day_of(r))));
        let inside = free.iter().filter(|r| days.contains(&overview::day_of(r))).count();
        let choices = free.iter().enumerate().map(|(i, r)| {
            let c = Choice::new(&r.id, format!("{}  {}", format::date(overview::day_of(r)), r.title())).detail(r.euro().map(|e| format::money(e, "EUR")).unwrap_or_default());
            if i == inside && i > 0 { c.line() } else { c }
        }).collect();
        self.choose("trip-receipts", choices, "", false, move |this, v, w, cx| {
            this.act(Action::Edit { receipt: v.into(), changes: vec![Change::Trip(t.id.clone())] }, cx);
            this.refresh(w, cx);
        }, window, cx);
    }

    fn open_trip_more(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = self.open_trip().cloned() else { return };
        let mut c = vec![Choice::new("export", "Zusammenstellen").icon("export")];
        if self.state.may_delete_trip(&t) {
            c.push(Choice::new("delete", "Löschen").icon("trash").danger().line());
        }
        self.choose("trip-more", c, "", false, move |this, v, w, cx| {
            if v == "export" {
                this.take_trip(w, cx);
                this.export_trip(&t, w, cx);
            } else if this.act(Action::DeleteTrip { trip: t.id.clone() }, cx) {
                this.trips.open = None;
                this.toast("Reise gelöscht".into(), Some(vec![Action::PutTrip(t.clone())]), cx);
                this.refresh(w, cx);
            }
        }, window, cx);
    }

    // ---- drawing

    pub fn render_trips(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let d = div().flex().flex_1().min_h_0().w_full();
        let one = self.is_narrow(window);
        let editor = self.open_trip().cloned().map(|t| self.trip_editor(&t, one, window, cx));
        let list = self.trip_list(cx);
        match editor {
            Some(e) if one => d.child(e),
            e => d.child(list.map(|l| if one { l.flex_1() } else { l.w(px(self.list_width(window))).flex_shrink_0().border_r_1().border_color(cx.look().line) })).when(!one, |d| {
                d.child(e.unwrap_or_else(|| div().flex_1().h_full()))
            }),
        }
    }

    fn trip_list(&self, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let mut all: Vec<&Trip> = self.state.trips.iter().filter(|t| t.deleted.is_none()).collect();
        all.sort_by_key(|t| (std::cmp::Reverse(t.start), &t.id));
        let n = all.len();
        let rows: Vec<_> = all.into_iter().enumerate().map(|(i, trip)| {
            let s = self.settle(trip);
            let active = self.trips.open.as_ref() == Some(&trip.id);
            let id = trip.id.clone();
            let who = self.state.all.then(|| self.state.person_name(&trip.person).to_string()).filter(|n| !n.is_empty());
            let second = who.into_iter().chain([span(trip)]).collect::<Vec<_>>().join(", ");
            div()
                .id(("trip", i))
                .relative()
                .flex()
                .flex_col()
                .justify_center()
                .h(px(58.))
                .mx(px(16.))
                .px(px(EDGE - 16.))
                .rounded(px(8.))
                .cursor_default()
                .tab_index(0)
                .focus_visible(|s| s.bg(t.hover))
                .map(|d| if active { d.bg(t.selected) } else { d.hover(|s| s.bg(t.hover)) })
                .child(div().flex().gap(px(12.)).child(div().flex_1().min_w_0().truncate().strong().child(name(trip))).child(div().digits().child(format::money(s.refund, "EUR"))))
                .child(
                    div()
                        .flex()
                        .gap(px(12.))
                        .small()
                        .text_color(t.muted)
                        .pt(px(1.))
                        .child(div().flex_1().min_w_0().truncate().child(second))
                        .when(self.state.unsent.contains(&trip.id), |d| d.child(icon("cloud-arrow-up").size(px(14.))))
                        .when(trip.status != Status::Open, |d| d.child(status(trip, cx))),
                )
                .on_click(cx.listener(move |this, _, w, cx| this.show_trip(Some(id.clone()), w, cx)))
        }).collect();
        div()
            .flex()
            .flex_col()
            .h_full()
            .min_w_0()
            .bg(t.surface)
            .child(
                self.page_head("Reisen", if n == 1 { "1 Reise".to_string() } else { format!("{n} Reisen") }, cx).child(button("new-trip", Kind::Plain, cx).child(icon("plus").size(px(14.))).child("Neue Reise").on_click(cx.listener(|this, _, w, cx| this.new_trip(w, cx)))),
            )
            .child(if n == 0 {
                div().flex_1().flex().flex_col().items_center().justify_center().gap(px(12.)).text_color(t.muted).child("Noch keine Reise.").child(button("first-trip", Kind::Primary, cx).child("Neue Reise").on_click(cx.listener(|this, _, w, cx| this.new_trip(w, cx)))).into_any_element()
            } else {
                div().id("trips").flex_1().min_h_0().overflow_y_scroll().pb(px(12.)).children(rows).into_any_element()
            })
    }

    fn trip_field(&self, f: Typed, label: &'static str, edit: bool, trip: &Trip, window: &Window, cx: &mut Context<Self>) -> Div {
        let d = div().flex_1().min_w_0();
        if !edit {
            return d.child(plain(written(trip, f)));
        }
        let i = &self.trips.inputs[&f];
        let on = i.read(cx).focus_handle(cx).is_focused(window);
        let (day, key) = (matches!(f, Typed::StartDay | Typed::EndDay), SharedString::from(format!("trip-{f:?}")));
        d.child(field_shell(key.clone(), on, false, cx).relative().child(self.anchor(key.clone())).child(div().flex_1().min_w_0().digits().child(input(i).appearance(false).px_0().body().aria_label(label))).when(day, |d| {
            let now = if f == Typed::StartDay { trip.start } else { trip.end }.date();
            d.child(div().id("calendar").role(Role::Button).aria_label("Kalender").occlude().cursor_pointer().text_color(cx.look().muted).child(icon("calendar-blank")).on_click(cx.listener(move |this, _, w, cx| {
                this.pick_date(key.clone(), Some(now), move |this, day, w, cx| {
                    let i = this.trips.inputs[&f].clone();
                    i.update(cx, |i, cx| i.set_value(format::date(day), w, cx));
                    this.take_trip(w, cx);
                }, w, cx)
            })))
        }))
    }

    /// Opens a list; `text` is what has been chosen.
    pub fn select_field(&self, key: impl Into<SharedString>, label: &'static str, text: String, edit: bool, open: impl Fn(&mut Desk, &mut Window, &mut Context<Desk>) + 'static, cx: &mut Context<Self>) -> AnyElement {
        if !edit {
            return plain(text).into_any_element();
        }
        let (t, key) = (cx.look().clone(), key.into());
        let on = self.popup.as_ref().is_some_and(|p| p.key == key);
        field_shell(key.clone(), on, false, cx)
            .relative()
            .cursor_pointer()
            .tab_index(0)
            .role(Role::ComboBox)
            .aria_label(label)
            .aria_value(text.clone())
            .focus_visible(|s| s.border_color(t.accent))
            .child(self.anchor(key))
            .child(div().flex_1().min_w_0().truncate().map(|d| if text.is_empty() { d.text_color(t.muted).child(crate::fields::EMPTY) } else { d.child(text) }))
            .child(div().text_color(t.muted).child(icon("caret-down").size(px(14.))))
            .on_click(cx.listener(move |this, _, w, cx| open(this, w, cx)))
            .into_any_element()
    }

    fn trip_editor(&self, trip: &Trip, one: bool, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let edit = self.may_edit_trip(trip);
        let s = self.settle(trip);
        let close = icon_button("trip-close", "x", "Schließen (Esc)", cx).on_click(cx.listener(|this, _, w, cx| this.show_trip(None, w, cx)));
        let bar = div()
            .flex()
            .h(px(BAR))
            .flex_shrink_0()
            .items_center()
            .gap(px(8.))
            .pl(px(EDGE))
            .pr(px(14.))
            .border_b_1()
            .border_color(t.line)
            .child(div().min_w_0().truncate().title().child(name(trip)))
            .child(div().pl(px(6.)).flex_shrink_0().child(status(trip, cx)))
            .child(div().flex_1())
            .child(icon_button("trip-more", "dots-three", "Mehr", cx).relative().child(self.anchor("trip-more")).on_click(cx.listener(|this, _, w, cx| this.open_trip_more(w, cx))))
            .children(one.then_some(close));
        let row = |label: &'static str, control: AnyElement, cx: &App| div().pl(px(14.)).pr(px(6.)).py(px(3.)).child(labelled(label, control, cx));
        let wrong = |fields: &[Typed]| self.trips.wrong.filter(|w| fields.contains(&w.0)).map(|w| div().pt(px(3.)).pl(px(8.)).small().text_color(t.danger).child(w.1));
        let when = |day: Typed, time: Typed, label: &'static str, this: &Self, cx: &mut Context<Self>| {
            row(label, div().child(div().flex().gap(px(6.)).child(this.trip_field(day, label, edit, trip, window, cx)).child(div().w(px(84.)).flex().child(this.trip_field(time, "Uhrzeit", edit, trip, window, cx)))).children(wrong(&[day, time])).into_any_element(), cx)
        };
        let question = self.trip_question(trip, window, cx);
        let ruling = ruling(&trip.reason, trip.paid.as_ref(), cx).map(|d| div().px(px(EDGE)).pt(px(16.)).max_w(WIDTH).child(d));
        let two_days = trip.end.date() == trip.start.date() + Days::new(1);
        let no_night = trip.no_night;
        let mut rows = vec![
            row("Anlass", self.trip_field(Typed::Title, "Anlass", edit, trip, window, cx).into_any_element(), cx),
            row("Ort", div().flex().gap(px(6.)).child(self.trip_field(Typed::Place, "Ort", edit, trip, window, cx)).child(div().flex_1().min_w_0().child(self.select_field("trip-rate", "Land", rates::name(&self.state.rates, &trip.rate).to_string(), edit, |d, w, cx| d.choose_trip_value("trip-rate", w, cx), cx))).into_any_element(), cx),
            when(Typed::StartDay, Typed::StartTime, "Beginn", self, cx),
            when(Typed::EndDay, Typed::EndTime, "Ende", self, cx),
        ];
        if two_days && (edit || no_night) {
            let tick = self.tick("no-night", no_night, edit, cx).child("Ohne Übernachtung").when(edit, |d| {
                d.on_click(cx.listener(move |this, _, w, cx| {
                    if let Some(mut t) = this.open_trip().cloned() {
                        t.no_night = !no_night;
                        this.put_trip(t, w, cx);
                    }
                }))
            });
            rows.push(row("", tick.into_any_element(), cx));
        }
        rows.push(row("Kunde oder Projekt", self.select_field("trip-project", "Kunde oder Projekt", trip.project.clone(), edit, |d, w, cx| d.choose_trip_value("trip-project", w, cx), cx), cx));
        rows.push(row("Kostenstelle", self.select_field("trip-cost", "Kostenstelle", self.state.lists.cost_center(&trip.cost_center).unwrap_or_default(), edit, |d, w, cx| d.choose_trip_value("trip-cost", w, cx), cx), cx));
        let fields = crate::fields::group("Angaben", rows, cx);
        let foot = self.trip_foot(trip, cx);
        div().flex().flex_col().flex_1().min_w_0().h_full().bg(t.surface).child(bar).child(
            div()
                .id(SharedString::from(format!("trip-{}", trip.id)))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .children(ruling)
                .children(question)
                .child(fields.max_w(WIDTH))
                .child(self.meals(trip, &s, edit, one, cx).max_w(WIDTH))
                .child(self.trip_receipts(trip, &s, cx).max_w(WIDTH))
                .child(sums(&s, cx).max_w(WIDTH).pb(px(20.))),
        )
        .children(foot)
    }

    fn tick(&self, id: impl Into<ElementId>, on: bool, edit: bool, cx: &App) -> Stateful<Div> {
        let t = cx.look().clone();
        div().id(id).flex().h(px(CONTROL)).px(px(7.)).gap(px(8.)).items_center().rounded(px(6.)).border_1().border_color(transparent_black()).when(edit, |d| d.cursor_pointer().tab_index(0).focus_visible(|s| s.border_color(t.accent))).when(!edit, |d| d.opacity(0.6)).role(Role::CheckBox).child(checkbox(on, cx))
    }

    fn trip_question(&self, trip: &Trip, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        if trip.question.is_empty() {
            return None;
        }
        let t = cx.look().clone();
        let mine = trip.status == Status::Question && trip.person == self.state.me.id;
        let on = self.trips.answer.read(cx).focus_handle(cx).is_focused(window);
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .mx(px(EDGE))
                .mt(px(16.))
                .px(px(14.))
                .pt(px(12.))
                .pb(px(14.))
                .max_w(WIDTH - px(2. * EDGE))
                .rounded(px(8.))
                .border_1()
                .map(|d| if trip.status == Status::Question { d.bg(t.warn_soft).border_color(t.warn_line) } else { d.bg(t.card).border_color(t.line) })
                .child(div().strong().child(trip.question.clone()))
                .when(!trip.answer.is_empty(), |d| d.child(trip.answer.clone()))
                .when(mine, |d| {
                    d.child(
                        div()
                            .flex()
                            .gap(px(6.))
                            .child(box_shell("trip-answer", on, cx).flex_1().child(div().flex_1().min_w_0().child(input(&self.trips.answer).appearance(false).px_0().body())))
                            .child(button("send-trip-answer", Kind::Primary, cx).child("Antworten").on_click(cx.listener(|this, _, w, cx| this.answer_trip(w, cx)))),
                    )
                }),
        )
    }

    /// Day by day, which meals were provided and what remains.
    fn meals(&self, trip: &Trip, s: &Settlement, edit: bool, narrow: bool, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let a = &s.allowance;
        // the place only matters when there is more than one
        let places = !rates::is_domestic(&trip.rate) || trip.days.iter().any(|d| d.rate.is_some());
        let paid = a.days.iter().any(|d| d.class != Class::Short);
        let (meal, money) = (px(if narrow { 52. } else { 72. }), px(84.));
        let head = |text: &'static str| div().w(meal).flex_shrink_0().text_center().child(text);
        let d = div().flex().flex_col().px(px(EDGE)).pt(px(16.)).child(div().flex().items_center().h(px(30.)).child(div().flex_1().strong().child("Verpflegung")));
        if !paid {
            return d.child(div().text_color(t.muted).child("Pauschalen gibt es ab mehr als 8 Stunden.")).children(a.notes.iter().map(|n| div().pt(px(6.)).text_color(t.warn).child(n.clone())));
        }
        d.child(
            div()
                .flex()
                .items_end()
                .small()
                .text_color(t.muted)
                .pb(px(6.))
                .border_b_1()
                .border_color(t.line)
                .child(div().flex_1().child("Gestellte Mahlzeiten ankreuzen"))
                .child(head("Frühstück"))
                .child(head("Mittag"))
                .child(head("Abend"))
                .child(div().w(meal).flex_shrink_0().text_center().child("Nacht pauschal"))
                .child(div().w(money).flex_shrink_0().text_right().child("Betrag")),
        )
        .children(a.days.iter().enumerate().map(|(i, day)| self.meal_row(trip, day, i, places, edit, meal, money, cx)))
        .children(a.notes.iter().map(|n| div().pt(px(6.)).small().text_color(t.warn).child(n.clone())))
    }

    #[allow(clippy::too_many_arguments)]
    fn meal_row(&self, trip: &Trip, day: &AllowanceDay, i: usize, places: bool, edit: bool, meal: Pixels, money: Pixels, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let date = day.date;
        let set = trip.days.iter().find(|d| d.date == date).cloned().unwrap_or_default();
        let box_at = |k: usize, on: bool, change: fn(&mut Day), cx: &mut Context<Self>| {
            div().w(meal).flex_shrink_0().flex().justify_center().child(self.tick(ElementId::from(("meal", i * 4 + k)), on, edit, cx).when(edit, |d| d.on_click(cx.listener(move |this, _, w, cx| this.day_of_trip(date, change, w, cx)))))
        };
        let last = date == trip.end.date();
        use chrono::Datelike as _;
        let weekday = ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"][date.weekday().num_days_from_monday() as usize];
        let key = SharedString::from(format!("trip-place-{date}"));
        let none = day.class == Class::Short;
        div()
            .border_b_1()
            .border_color(t.line)
            .py(px(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .min_h(px(34.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().flex().gap(px(8.)).child(div().digits().child(format!("{weekday} {}", format::date(date)))).child(div().flex_1().min_w_0().truncate().text_color(t.muted).child(day.class.label())))
                            .when(places, |d| {
                                d.child(div().id(key.clone()).relative().small().text_color(t.muted).flex().items_center().gap(px(4.)).child(self.anchor(key)).child(day.name.clone()).when(edit, |d| {
                                    d.cursor_pointer().hover(|s| s.text_color(t.ink)).child(icon("caret-down").size(px(10.))).on_click(cx.listener(move |this, _, w, cx| this.choose_place_of_day(date, w, cx)))
                                }))
                            }),
                    )
                    .child(box_at(0, set.breakfast, |d| d.breakfast ^= true, cx))
                    .child(box_at(1, set.lunch, |d| d.lunch ^= true, cx))
                    .child(box_at(2, set.dinner, |d| d.dinner ^= true, cx))
                    .child(if last { div().w(meal).flex_shrink_0() } else { box_at(3, set.flat_night, |d| d.flat_night ^= true, cx) })
                    .child(div().w(money).flex_shrink_0().text_right().digits().when(none, |d| d.text_color(t.muted)).child(format::money(day.total, "EUR"))),
            )
            .when(!day.note.is_empty(), |d| d.child(div().small().text_color(t.warn).pb(px(4.)).child(day.note.clone())))
    }

    fn trip_receipts(&self, trip: &Trip, s: &Settlement, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let may = self.may_edit_trip(trip);
        let rows: Vec<_> = s.receipts.iter().filter_map(|id| self.state.receipt(id)).enumerate().map(|(i, r)| {
            let (id, out) = (r.id.clone(), r.id.clone());
            let hint = s.hints.iter().find(|h| h.receipt == r.id).map(|h| h.text.clone());
            let group = SharedString::from(format!("trip-receipt-{i}"));
            div()
                .id(("trip-receipt", i))
                .group(group.clone())
                .mx(px(-8.))
                .px(px(8.))
                .py(px(6.))
                .rounded(px(6.))
                .cursor_pointer()
                .hover(|s| s.bg(t.hover))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(div().w(px(84.)).flex_shrink_0().digits().text_color(t.muted).child(format::date(overview::day_of(r))))
                        .child(div().flex_1().min_w_0().truncate().child(r.title().to_string()))
                        .when(!r.fields.payment.is_refunded(), |d| d.child(div().text_color(t.muted).child(r.fields.payment.label())))
                        .when(self.may_edit(r), |d| {
                            d.child(div().id(("trip-out", i)).opacity(0.).group_hover(group, |s| s.opacity(1.)).text_color(t.muted).child(icon("x").size(px(14.))).tip("Aus der Reise nehmen").on_click(cx.listener(move |this, _, w, cx| {
                                cx.stop_propagation();
                                this.act(Action::Edit { receipt: out.clone(), changes: vec![Change::Trip(String::new())] }, cx);
                                this.refresh(w, cx);
                            })))
                        })
                        .child(div().w(px(84.)).flex_shrink_0().text_right().digits().child(r.euro().map(|e| format::money(e, "EUR")).unwrap_or("Ohne Betrag".into()))),
                )
                .when_some(hint, |d, h| d.child(div().pl(px(96.)).small().text_color(t.warn).child(h)))
                .on_click(cx.listener(move |this, _, w, cx| this.go_to_receipt(id.clone(), w, cx)))
        }).collect();
        div()
            .flex()
            .flex_col()
            .px(px(EDGE))
            .pt(px(16.))
            .child(
                div().flex().items_center().h(px(30.)).child(div().flex_1().strong().child("Belege")).when(may, |d| {
                    d.child(button("trip-receipts", Kind::Quiet, cx).relative().mr(px(-7.)).child(self.anchor("trip-receipts")).child(icon("plus").size(px(14.))).child("Zuordnen").on_click(cx.listener(|this, _, w, cx| this.add_to_trip(w, cx))))
                }),
            )
            .children(rows)
    }

    fn trip_foot(&self, trip: &Trip, cx: &mut Context<Self>) -> Option<Div> {
        if !self.state.me.admin {
            return None;
        }
        let t = cx.look().clone();
        let set = |id: &'static str, kind: Kind, text: &'static str, to: Status, cx: &mut Context<Self>| {
            let trip = trip.id.clone();
            button(id, kind, cx).child(text).on_click(cx.listener(move |this, _, w, cx| {
                this.take_trip(w, cx);
                this.act(Action::SetTripStatus { trip: trip.clone(), status: to, text: String::new() }, cx);
                this.refresh(w, cx);
            }))
        };
        let d = div().flex().h(px(BAR)).flex_shrink_0().items_center().justify_end().gap(px(8.)).px(px(EDGE)).border_t_1().border_color(t.line);
        Some(match trip.status {
            Status::Checked => {
                // with its receipts, as far as they are checked too
                let due = self.due_of(&trip.person).payout;
                let of_trip = |id: &str| id == trip.id || self.state.receipt(id).is_some_and(|r| r.fields.trip == trip.id);
                let ids: Vec<String> = due.receipts.iter().chain(&due.trips).map(|(id, _)| id.clone()).filter(|id| of_trip(id)).collect();
                d.child(set("trip-reopen", Kind::Plain, "Wieder öffnen", Status::Open, cx)).when(!ids.is_empty(), |d| {
                    d.child(button("trip-refund", Kind::Primary, cx).child("Ausgezahlt").tip("Die Pauschalen und alle geprüften Belege der Reise").on_click(cx.listener(move |this, _, w, cx| {
                        this.take_trip(w, cx);
                        this.pay_these(&ids, w, cx)
                    })))
                })
            }
            Status::Refunded if trip.paid.is_some() => {
                let id = trip.paid.as_ref().map(|p| p.payout.clone()).unwrap_or_default();
                d.child(button("trip-unpay", Kind::Plain, cx).child("Auszahlung zurücknehmen").on_click(cx.listener(move |this, _, w, cx| this.unpay(id.clone(), w, cx))))
            }
            Status::Refunded | Status::Rejected => d.child(set("trip-reopen", Kind::Plain, "Wieder öffnen", Status::Open, cx)),
            s => d
                .child({
                    let id = trip.id.clone();
                    button("trip-reject", Kind::Quiet, cx).ml(px(-12.)).child("Ablehnen").on_click(cx.listener(move |this, _, w, cx| this.compose(Purpose::RejectTrip(id.clone()), false, w, cx)))
                })
                .child(div().flex_1())
                .when(s != Status::Question, |d| {
                    let id = trip.id.clone();
                    d.child(button("trip-ask", Kind::Plain, cx).child("Rückfrage").on_click(cx.listener(move |this, _, w, cx| this.compose(Purpose::TripQuestion(id.clone()), false, w, cx))))
                })
                .child(set("trip-check", Kind::Primary, "Geprüft", Status::Checked, cx)),
        })
    }
}

fn status(t: &Trip, cx: &App) -> Div {
    let (text, tone, face) = match t.status {
        Status::Question => ("Rückfrage", Tone::Warn, Face::Act),
        Status::Checked => ("Geprüft", Tone::Plain, Face::Checked),
        Status::Refunded => ("Erstattet", Tone::Good, Face::Refunded),
        Status::Rejected => ("Abgelehnt", Tone::Bad, Face::Bad),
        _ => ("Offen", Tone::Plain, Face::Pale),
    };
    standing(text, tone, coins(face, 4.5, 0., cx).into_any_element(), false, cx)
}

pub fn name(t: &Trip) -> String {
    [&t.title, &t.place].into_iter().find(|s| !s.is_empty()).cloned().unwrap_or("Ohne Anlass".into())
}

fn sums(s: &Settlement, cx: &App) -> Div {
    let t = cx.look().clone();
    let a = &s.allowance;
    let line = |label: &str, v: i64| div().flex().py(px(3.)).child(div().flex_1().text_color(t.muted).child(label.to_string())).child(div().digits().child(format::money(v, "EUR")));
    div()
        .flex()
        .flex_col()
        .px(px(EDGE))
        .py(px(14.))
        .child(line("Verpflegung", a.base - a.reduction))
        .when(a.nights != 0, |d| d.child(line("Übernachtung pauschal", a.nights)))
        .when(s.by_person != 0, |d| d.child(line("Selbst bezahlte Belege", s.by_person)))
        .child(div().flex().mt(px(6.)).pt(px(8.)).border_t_1().border_color(t.line).strong().child(div().flex_1().child("Erstattung")).child(div().digits().child(format::money(s.refund, "EUR"))))
        .when(s.by_company != 0, |d| d.child(line("Von der Firma bezahlt", s.by_company)))
        .when(s.unknown > 0, |d| d.child(div().pt(px(6.)).text_color(t.warn).child(if s.unknown == 1 { "Ein Beleg hat noch keinen Betrag.".to_string() } else { format!("{} Belege haben noch keinen Betrag.", s.unknown) })))
        .children(s.hints.iter().filter(|h| h.receipt.is_empty()).map(|h| div().pt(px(6.)).text_color(t.warn).child(h.text.clone())))
}

/// A control with its name before it.
pub fn labelled(label: &'static str, control: impl IntoElement, cx: &App) -> Div {
    div().flex().child(div().w(crate::theme::pt(LABEL)).flex_shrink_0().h(px(CONTROL)).flex().items_center().text_color(cx.look().muted).child(label)).child(div().flex_1().min_w_0().child(control))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn times_as_people_type_them() {
        let t = |s: &str| parse_time(s).map(|t| t.format("%H:%M").to_string()).unwrap_or_default();
        assert_eq!([t("8"), t("8:30"), t("830"), t("1745"), t("08.05"), t("18 Uhr")], ["08:00", "08:30", "08:30", "17:45", "08:05", "18:00"]);
        assert_eq!([t(""), t("25"), t("8:61"), t("abends"), t("-1"), t("1234567")], ["", "", "", "", "", ""]);
    }

    #[::core::prelude::v1::test]
    fn a_later_beginning_takes_the_end_along() {
        let at = |d, h| NaiveDate::from_ymd_opt(2027, 1, d).unwrap().and_hms_opt(h, 0, 0).unwrap();
        let mut t = Trip { start: at(1, 8), end: at(1, 18), ..Default::default() };
        moved(&mut t, at(12, 7));
        assert_eq!(t.end, at(12, 17));
        moved(&mut t, at(12, 9));
        assert_eq!(t.end, at(12, 17));
        assert_eq!(span(&t), "12. Januar 2027");
        t.end = at(14, 9);
        assert_eq!(span(&t), "12. bis 14. Januar 2027");
    }
}
