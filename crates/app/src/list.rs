//! The receipts: which ones, searched, filtered, sorted, added up. Columns where there is room for them.

use crate::desk::Desk;
use crate::popup::Choice;
use crate::coin::{self, Face};
use crate::theme::{CONTROL, EDGE, HEAD, Look as _, PANEL, Type as _, alpha};
use crate::ui::*;
use chrono::{Datelike, Months, NaiveDate};
use gpui_kit::component::{VirtualListScrollHandle, v_virtual_list};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_model::overview::{self, Filter, GroupBy, Sum};
use groschen_model::{HintKind, Receipt, Status, format, payout};
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::rc::Rc;

pub enum Row {
    Group { name: String, sum: Sum },
    Receipt { id: String },
}

/// Which receipts are listed: an entry of the bar on the left.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    All,
    /// Whoever sits here has to do something.
    Turn,
    /// Nobody has looked at them yet.
    Check,
    Refund,
    /// Paid, rejected, or paid by the company in the first place.
    Done,
    Trip(String),
    Person(String),
    /// Chosen by another page, under this name.
    These(&'static str, Vec<String>),
}

impl Place {
    pub const STATES: [Place; 5] = [Place::All, Place::Turn, Place::Check, Place::Refund, Place::Done];

    pub fn icon(&self) -> &'static str {
        match self {
            Place::All => "receipt",
            Place::Turn => "warning-circle",
            Place::Check => "hourglass-medium",
            Place::Refund => "hand-coins",
            Place::Done => "check-circle",
            Place::Trip(_) => "suitcase-rolling",
            Place::Person(_) => "user",
            Place::These(..) => "receipt",
        }
    }
}

/// Every receipt that is still open is either somebody's turn or waits to be checked.
fn is_turn(r: &Receipt, me: &str) -> bool {
    match r.status {
        Status::Question => r.person == me,
        Status::Open => r.is_to_fill() || r.needs_attention(),
        _ => false,
    }
}

fn belongs(r: &Receipt, place: &Place, me: &str) -> bool {
    match place {
        Place::All => true,
        Place::Turn => is_turn(r, me),
        Place::Check => !r.status.is_closed() && !is_turn(r, me),
        Place::Refund => payout::is_due(r),
        Place::Done => r.status.is_closed() && !payout::is_due(r),
        Place::Trip(t) => r.fields.trip == *t,
        Place::Person(p) => r.person == *p,
        Place::These(_, ids) => ids.contains(&r.id),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    What,
    Date,
    Person,
    Category,
    Status,
    Amount,
}

pub struct ListState {
    pub place: Place,
    pub filter: Filter,
    pub period: Period,
    pub by: Option<GroupBy>,
    /// And whether the largest comes first.
    sort: (Column, bool),
    pub filter_open: bool,
    pub rows: Rc<Vec<Row>>,
    sizes: Rc<Vec<Size<Pixels>>>,
    pub sum: Sum,
    /// Chosen together. Empty while there is only one.
    pub picked: BTreeSet<String>,
    /// Where the keyboard is in the list; the open receipt while there is one.
    pub at: Option<String>,
    /// Where a selection with Shift begins.
    from: Option<String>,
    pub scroll: VirtualListScrollHandle,
}

impl Default for ListState {
    fn default() -> Self {
        Self { place: Place::All, filter: Filter::default(), period: Period::All, by: None, sort: (Column::Date, true), filter_open: false, rows: Rc::default(), sizes: Rc::default(), sum: Sum::default(), picked: BTreeSet::new(), at: None, from: None, scroll: VirtualListScrollHandle::new() }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Period {
    #[default]
    All,
    ThisMonth,
    LastMonth,
    ThisQuarter,
    ThisYear,
    LastYear,
}

impl Period {
    const ALL: [Period; 6] = [Period::All, Period::ThisMonth, Period::LastMonth, Period::ThisQuarter, Period::ThisYear, Period::LastYear];

    pub fn label(self, today: NaiveDate) -> String {
        let (from, _) = self.days(today);
        match (self, from) {
            (Period::ThisMonth | Period::LastMonth, Some(d)) => format::month(d),
            (Period::ThisQuarter, Some(d)) => format!("{}. Quartal {}", d.month0() / 3 + 1, d.year()),
            (_, Some(d)) => d.year().to_string(),
            _ => "Gesamter Zeitraum".into(),
        }
    }

    /// First and last day.
    pub fn days(self, today: NaiveDate) -> (Option<NaiveDate>, Option<NaiveDate>) {
        let first = today.with_day(1).unwrap_or(today);
        let (start, months) = match self {
            Period::All => return (None, None),
            Period::ThisMonth => (first, 1),
            Period::LastMonth => (first - Months::new(1), 1),
            Period::ThisQuarter => (first - Months::new(first.month0() % 3), 3),
            Period::ThisYear => (first - Months::new(first.month0()), 12),
            Period::LastYear => (first - Months::new(first.month0() + 12), 12),
        };
        (Some(start), (start + Months::new(months)).pred_opt())
    }
}

const GROUP_H: f32 = 40.;
const ROW: f32 = 56.;
/// The names of the columns.
const HEADS: f32 = 36.;
/// From the frame around the list to what stands in it.
const INSET: f32 = 16.;

/// Which columns there is room for.
#[derive(Clone, Copy)]
struct Columns {
    date: bool,
    person: bool,
    category: bool,
    trip: bool,
    status: bool,
}

const COL_ICON: f32 = 34.;
const COL_DATE: f32 = 88.;
const COL_PERSON: f32 = 156.;
const COL_CATEGORY: f32 = 150.;
const COL_TRIP: f32 = 170.;
const COL_STATUS: f32 = 138.;
const COL_AMOUNT: f32 = 112.;
const BETWEEN: f32 = 16.;
/// From this width on the head of the list has room for the choice of the category.
const CATEGORY_FROM: f32 = 820.;

impl Columns {
    fn of(width: f32, everybody: bool, trips: bool) -> Self {
        Self { date: width >= 620., status: width >= 620., person: everybody && width >= 860., category: width >= if everybody { 980. } else { 820. }, trip: trips && width >= if everybody { 1180. } else { 1000. } }
    }
}

impl Desk {
    /// Works out anew which rows there are.
    pub fn arrange(&mut self, cx: &mut Context<Self>) {
        // the trip is gone, or only the own receipts are shown
        if match &self.list.place {
            Place::Trip(t) => self.state.trip(t).is_none_or(|t| t.deleted.is_some()),
            Place::Person(p) => !self.state.all || !self.state.people.iter().any(|x| x.id == *p),
            _ => false,
        } {
            self.list.place = Place::All;
        }
        let s = self.state.clone();
        let me = s.me.id.as_str();
        let l = &mut self.list;
        let today = self.clock;
        (l.filter.from, l.filter.until) = l.period.days(today);
        let mut shown: Vec<&Receipt> = s.receipts.iter().filter(|r| {
            belongs(r, &l.place, me) && l.filter.fits(r, &s.lists, s.person_name(&r.person))
        }).collect();
        overview::sort(&mut shown);
        let text = |r: &Receipt, c: Column| match c {
            Column::What => r.title().to_lowercase(),
            Column::Person => s.person_name(&r.person).to_lowercase(),
            Column::Category => s.lists.category(&r.fields.category).unwrap_or("").to_lowercase(),
            _ => String::new(),
        };
        let (column, down) = l.sort;
        if l.sort != (Column::Date, true) {
            // the sort is stable: what is equal stays newest first
            shown.sort_by(|a, b| {
                let o = match column {
                    Column::Date => overview::day_of(a).cmp(&overview::day_of(b)),
                    Column::Amount => a.euro().cmp(&b.euro()),
                    Column::Status => Status::ALL.iter().position(|s| *s == a.status).cmp(&Status::ALL.iter().position(|s| *s == b.status)),
                    c => match (text(a, c), text(b, c)) {
                        // what is missing comes last either way
                        (x, y) if x.is_empty() != y.is_empty() => return if x.is_empty() { Ordering::Greater } else { Ordering::Less },
                        (x, y) => x.cmp(&y),
                    },
                };
                if down { o.reverse() } else { o }
            });
        }
        l.sum = overview::sum(shown.iter().copied());
        let mut rows = vec![];
        match l.by {
            None => rows.extend(shown.iter().map(|r| Row::Receipt { id: r.id.clone() })),
            Some(by) => {
                for g in overview::group(&shown, by, &s.lists, &s.trips, |p| s.person_name(p).to_string()) {
                    rows.push(Row::Group { name: g.name, sum: g.sum });
                    rows.extend(g.receipts.iter().map(|r| Row::Receipt { id: r.id.clone() }));
                }
            }
        }
        l.sizes = Rc::new(rows.iter().map(|r| size(px(0.), px(if matches!(r, Row::Group { .. }) { GROUP_H } else { ROW }))).collect());
        l.rows = Rc::new(rows);
        let there: BTreeSet<&str> = shown.iter().map(|r| r.id.as_str()).collect();
        l.picked.retain(|p| there.contains(p.as_str()));
        if l.at.as_ref().is_some_and(|a| !there.contains(a.as_str()) && self.open.as_ref() != Some(a)) {
            l.at = None;
        }
        cx.notify();
    }

    /// Shows other receipts: what an entry on the left does.
    pub fn go_place(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != crate::desk::Page::Receipts {
            self.go(crate::desk::Page::Receipts, window, cx);
        }
        self.open(None, window, cx);
        if self.list.place != place {
            self.list.place = place;
            self.list.picked.clear();
            self.list.at = None;
            self.list.scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
        self.arrange(cx);
        window.focus(&self.list_focus, cx);
    }

    /// By another column, or the other way round.
    pub fn sort_by(&mut self, column: Column, cx: &mut Context<Self>) {
        // the newest and the largest first, names from A to Z
        let first = matches!(column, Column::Date | Column::Amount);
        self.list.sort = if self.list.sort.0 == column { (column, !self.list.sort.1) } else { (column, first) };
        self.arrange(cx);
    }

    pub fn place_name(&self, place: &Place) -> String {
        match place {
            Place::All => "Alle Belege".into(),
            Place::Turn => "Du bist dran".into(),
            Place::Check => "Zu prüfen".into(),
            Place::Refund => "Zu erstatten".into(),
            Place::Done => "Erledigt".into(),
            Place::Trip(t) => self.state.trip(t).map(|t| if t.title.is_empty() { "Reise".into() } else { t.title.clone() }).unwrap_or_default(),
            Place::Person(p) => self.state.person_name(p).into(),
            Place::These(name, _) => (*name).into(),
        }
    }

    pub fn is_at(&self, r: &Receipt, place: &Place) -> bool {
        r.deleted.is_none() && belongs(r, place, &self.state.me.id)
    }

    /// "12. Jan.", with the year when it is another one.
    pub fn short_day(&self, r: &Receipt) -> String {
        let day = overview::day_of(r);
        if day.year() == self.clock.year() { format!("{}. {}", day.day(), short_month(day)) } else { format::date(day) }
    }

    /// The same as [`Desk::mark`] in coins.
    fn face(&self, r: &Receipt) -> Face {
        match (r.status, self.mark(r).0) {
            (_, Tone::Bad) => Face::Bad,
            (_, Tone::Warn) => Face::Act,
            (Status::Reading, _) => Face::Ring,
            (Status::Checked, _) => Face::Checked,
            (Status::Refunded, _) => Face::Refunded,
            _ => Face::Pale,
        }
    }

    /// Where a receipt stands, as a word with its coins. They turn over when it has just got there.
    pub fn status(&self, r: &Receipt, column: bool, cx: &App) -> Div {
        let (tone, word) = self.mark(r);
        let face = self.face(r);
        let coins = match self.moved.get(&r.id) {
            Some(at) if at.elapsed() < coin::TURN => coin::turning(SharedString::from(format!("turn-{}-{word}", r.id)), face, 4.5, cx),
            _ => coin::coins(face, 4.5, 0., cx).into_any_element(),
        };
        standing(word, tone, coins, column, cx)
    }

    /// How many receipts are where, whatever is searched or filtered: for `Place::STATES`.
    pub fn place_counts(&self) -> [usize; 5] {
        let mut n = [0; 5];
        for r in self.state.receipts.iter().filter(|r| r.deleted.is_none()) {
            n[0] += 1;
            n[match r.status {
                _ if is_turn(r, &self.state.me.id) => 1,
                _ if payout::is_due(r) => 3,
                s if s.is_closed() => 4,
                _ => 2,
            }] += 1;
        }
        n
    }

    /// The receipts in the order they are listed.
    pub fn listed(&self) -> Vec<String> {
        self.list.rows.iter().filter_map(|r| match r { Row::Receipt { id, .. } => Some(id.clone()), _ => None }).collect()
    }

    /// What an action on the list is about: the selection, or else the one receipt.
    pub fn chosen_receipts(&self) -> Vec<String> {
        if self.list.picked.is_empty() { self.open.iter().chain(self.list.at.iter()).take(1).cloned().collect() } else { self.listed().into_iter().filter(|i| self.list.picked.contains(i)).collect() }
    }

    /// Up and down, with Shift to choose several.
    pub fn step(&mut self, by: isize, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        let all = self.listed();
        if all.is_empty() {
            return;
        }
        let now = self.open.as_ref().or(self.list.at.as_ref()).and_then(|o| all.iter().position(|i| i == o));
        let to = match now {
            Some(i) => i.saturating_add_signed(by).min(all.len() - 1),
            None if by < 0 => all.len() - 1,
            None => 0,
        };
        if extend {
            self.select(&all[to].clone(), true, false, window, cx);
        } else {
            // the sheet goes along, but it is not opened by walking through the list
            self.list.picked.clear();
            (self.list.at, self.list.from) = (Some(all[to].clone()), Some(all[to].clone()));
            if self.open.is_some() {
                self.open(Some(all[to].clone()), window, cx);
            }
            cx.notify();
        }
        self.reveal(&all[to]);
    }

    pub fn reveal(&self, id: &str) {
        if let Some(i) = self.list.rows.iter().position(|r| matches!(r, Row::Receipt { id: r, .. } if r == id)) {
            // with its heading, when it is the first one below it
            let i = if i > 0 && matches!(self.list.rows[i - 1], Row::Group { .. }) { i - 1 } else { i };
            self.list.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
        }
    }

    /// A click on a receipt: opens it, chooses from the last one to here (`extend`), or one more (`toggle`).
    pub fn select(&mut self, id: &str, extend: bool, toggle: bool, window: &mut Window, cx: &mut Context<Self>) {
        let start = self.list.from.clone().or(self.open.clone()).or(self.list.at.clone());
        if extend && let Some(start) = start {
            let all = self.listed();
            if let (Some(a), Some(b)) = (all.iter().position(|i| *i == start), all.iter().position(|i| i == id)) {
                self.list.picked = all[a.min(b)..=a.max(b)].iter().cloned().collect();
            }
            self.list.from = Some(start);
            self.open(None, window, cx);
        } else if toggle {
            self.open(None, window, cx);
            if !self.list.picked.remove(id) {
                self.list.picked.insert(id.into());
            }
            self.list.from = Some(id.into());
        } else {
            self.list.picked.clear();
            self.list.from = Some(id.into());
            self.open(Some(id.into()), window, cx);
        }
        self.list.at = Some(id.into());
        cx.notify();
    }

    /// Where a receipt stands, in a word.
    pub fn mark(&self, r: &Receipt) -> (Tone, &'static str) {
        if self.state.failures.iter().any(|f| f.target == r.id) {
            return (Tone::Bad, "Fehler");
        }
        match r.status {
            Status::Reading if !r.reading.problem.is_empty() => return (Tone::Warn, "Wartet"),
            Status::Reading => return (Tone::Plain, "Wird gelesen"),
            Status::Question => return (Tone::Warn, "Rückfrage"),
            Status::Checked => return (Tone::Plain, "Geprüft"),
            Status::Refunded => return (Tone::Good, "Erstattet"),
            Status::Rejected => return (Tone::Bad, "Abgelehnt"),
            Status::Open => {}
        }
        if r.is_to_fill() {
            return (Tone::Warn, "Ausfüllen");
        }
        match r.hints.iter().find(|h| h.kind.is_warning()).map(|h| h.kind) {
            Some(HintKind::Duplicate) => (Tone::Warn, "Doppelt?"),
            Some(HintKind::Missing) => (Tone::Warn, "Angabe fehlt"),
            Some(_) => (Tone::Warn, "Auffällig"),
            None if r.doubts().next().is_some() => (Tone::Warn, "Unsicher"),
            None if r.euro().is_none() => (Tone::Warn, "Ohne Betrag"),
            None => (Tone::Plain, "Offen"),
        }
    }

    fn amount_of(r: &Receipt) -> String {
        match (r.fields.gross, r.euro()) {
            (_, Some(e)) => format::money(e, "EUR"),
            (Some(g), None) => format::money(g, r.currency()),
            _ => String::new(),
        }
    }

    // ---- filters

    fn filter_words(&self) -> Vec<String> {
        let (f, s) = (&self.list.filter, &self.state);
        let mut w = vec![];
        if self.list.period != Period::All {
            w.push(self.list.period.label(self.clock));
        }
        w.extend(f.category.as_ref().map(|c| s.lists.category(c).unwrap_or(c).to_string()));
        w.extend(f.person.as_ref().map(|p| s.person_name(p).to_string()));
        w.extend(f.trip.as_ref().and_then(|t| s.trip(t)).map(|t| t.title.clone()));
        w.extend(f.project.clone());
        w.extend(f.cost_center.as_ref().and_then(|c| s.lists.cost_center(c)));
        w
    }

    pub fn clear_filter(&mut self, cx: &mut Context<Self>) {
        self.list.filter = Filter { search: std::mem::take(&mut self.list.filter.search), ..Default::default() };
        self.list.period = Period::All;
        self.arrange(cx);
    }

    fn open_filter(&mut self, which: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let (f, s, today) = (&self.list.filter, &self.state, self.clock);
        let any = |label: &str, mut v: Vec<Choice>| {
            v.insert(0, Choice::new("", label));
            v
        };
        let (choices, now): (Vec<Choice>, Option<String>) = match which {
            "period" => (Period::ALL.iter().enumerate().map(|(i, p)| Choice::new(i.to_string(), p.label(today))).collect(), Period::ALL.iter().position(|p| *p == self.list.period).map(|i| i.to_string())),
            "category" => (any("Alle Kategorien", s.lists.categories.iter().map(|c| Choice::new(&c.id, &c.name)).collect()), f.category.clone()),
            "person" => (any("Alle Personen", s.people.iter().map(|p| Choice::new(&p.id, &p.name)).collect()), f.person.clone()),
            "trip" => (any("Jede Reise", s.trips.iter().map(|t| Choice::new(&t.id, &t.title)).collect()), f.trip.clone()),
            "cost" => (any("Jede Kostenstelle", s.lists.cost_centers.iter().map(|c| Choice::new(&c.id, c.label())).collect()), f.cost_center.clone()),
            "project" => {
                let names: BTreeSet<&String> = s.receipts.iter().map(|r| &r.fields.project).filter(|p| !p.is_empty()).collect();
                (any("Jedes Projekt", names.into_iter().map(|p| Choice::new(p, p)).collect()), f.project.clone())
            }
            _ => (any("Nicht gruppieren", GroupBy::ALL.iter().enumerate().filter(|(_, g)| **g != GroupBy::Person || self.state.all).map(|(i, g)| Choice::new(i.to_string(), g.label())).collect()), GroupBy::ALL.iter().position(|g| Some(*g) == self.list.by).map(|i| i.to_string())),
        };
        self.choose(
            format!("filter-{which}"),
            choices,
            &now.unwrap_or_default(),
            false,
            move |this, v, _, cx| {
                let text = (!v.is_empty()).then(|| v.to_string());
                let i = v.parse::<usize>().ok();
                let f = &mut this.list.filter;
                match which {
                    "period" => this.list.period = i.and_then(|i| Period::ALL.get(i).copied()).unwrap_or_default(),
                    "category" => f.category = text,
                    "person" => f.person = text,
                    "trip" => f.trip = text,
                    "cost" => f.cost_center = text,
                    "project" => f.project = text,
                    _ => {
                        this.list.by = i.and_then(|i| GroupBy::ALL.get(i).copied());
                        this.prefs.grouped = i;
                        this.prefs.save();
                    }
                }
                this.arrange(cx);
            },
            window,
            cx,
        );
    }

    fn filter_panel(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let (f, s) = (&self.list.filter, &self.state);
        let select = |which: &'static str, label: &str, value: Option<String>, cx: &mut Context<Self>| {
            let key = format!("filter-{which}");
            let set = value.is_some();
            div().flex().flex_1().min_w(px(150.)).child(
                box_shell(SharedString::from(key.clone()), false, cx)
                    .relative()
                    .flex_1()
                    .cursor_pointer()
                    .tab_index(0)
                    .focus_visible(|s| s.border_color(t.accent))
                    .child(self.anchor(key))
                    .child(div().flex_1().min_w_0().truncate().when(!set, |d| d.text_color(t.muted)).child(value.unwrap_or(label.into())))
                    .child(icon("caret-down").size(px(12.)).text_color(t.muted))
                    .on_click(cx.listener(move |this, _, w, cx| this.open_filter(which, w, cx))),
            )
        };
        let period = (self.list.period != Period::All).then(|| self.list.period.label(self.clock));
        div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .px(px(EDGE))
            .pb(px(14.))
            .child(select("period", "Zeitraum", period, cx))
            .when(width < CATEGORY_FROM, |d| d.child(select("category", "Kategorie", f.category.as_ref().map(|c| s.lists.category(c).unwrap_or(c).into()), cx)))
            .when(s.all, |d| d.child(select("person", "Person", f.person.as_ref().map(|p| s.person_name(p).into()), cx)))
            .child(select("trip", "Reise", f.trip.as_ref().and_then(|i| s.trip(i)).map(|t| t.title.clone()), cx))
            .child(select("project", "Kunde oder Projekt", f.project.clone(), cx))
            .child(select("cost", "Kostenstelle", f.cost_center.as_ref().and_then(|c| s.lists.cost_center(c)), cx))
            .child(select("group", "Gruppieren", self.list.by.map(|g| format!("Nach {}", g.label())), cx))
    }

    // ---- drawing

    /// The name of the page and what it adds up to, beside what can be done here.
    fn list_head(&self, width: f32, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let alone = self.side_w == 0.;
        let sum = self.list.sum;
        let count = if sum.count == 1 { "1 Beleg".to_string() } else { format!("{} Belege", sum.count) };
        let money = |v: i64| div().strong().digits().child(format::money(v, "EUR"));
        let below = div().flex().gap(px(4.)).text_color(t.muted).text_size(px(13.)).whitespace_nowrap().map(|d| match sum.open {
            _ if sum.count == 0 => d.child(count),
            0 => d.child(format!("{count},")).child(money(sum.euro)),
            open => d.child(format!("{count}, noch offen")).child(money(open)),
        });
        let set = !self.filter_words().is_empty();
        let on = self.list.filter_open || set;
        let category = self.list.filter.category.as_ref().map(|c| self.state.lists.category(c).unwrap_or(c).to_string());
        let trip = match &self.list.place {
            Place::Trip(id) => Some(id.clone()),
            _ => None,
        };
        let name = self.place_name(&self.list.place);
        let title = if alone {
            // the entries of the bar that is not there
            button("places", Kind::Quiet, cx).relative().ml(px(-9.)).px(px(8.)).h(px(28.)).max_w_full().text_color(t.ink).headline().child(self.anchor("places")).child(div().min_w_0().truncate().child(name)).child(icon("caret-down").size(px(14.)).text_color(t.muted)).on_click(cx.listener(|this, _, w, cx| this.open_places(w, cx))).into_any_element()
        } else {
            div().headline().truncate().child(name).into_any_element()
        };
        let focused = self.search.read(cx).focus_handle(cx).is_focused(window);
        let queue = self.to_review().len();
        let room = width >= 700.;
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .child(
                div()
                    .flex()
                    .h(px(HEAD))
                    .items_center()
                    .gap(px(8.))
                    .px(px(EDGE))
                    .child(div().flex_1().min_w_0().child(div().flex().child(title)).child(below))
                    .when_some(trip, |d, id| {
                        d.child(button("to-trip", Kind::Plain, cx).child("Abrechnung").on_click(cx.listener(move |this, _, w, cx| {
                            this.go(crate::desk::Page::Trips, w, cx);
                            this.show_trip(Some(id.clone()), w, cx);
                        })))
                    })
                    .when(queue > 0 && matches!(self.list.place, Place::All | Place::Turn | Place::Check), |d| {
                        let b = if room { button("review", Kind::Plain, cx).child(icon("checks").size(px(15.)).text_color(t.muted)).child(format!("{queue} prüfen")) } else { icon_button("review", "checks", "Einen Beleg nach dem anderen prüfen", cx) };
                        d.child(b.on_click(cx.listener(|this, _, w, cx| this.start_review(w, cx))))
                    })
                    .map(|d| {
                        let b = if room { button("export-list", Kind::Plain, cx).child(icon("export").size(px(15.)).text_color(t.muted)).child("Zusammenstellen") } else { icon_button("export-list", "export", "Zusammenstellen", cx) };
                        d.child(b.on_click(cx.listener(|this, _, w, cx| this.export_list(w, cx))))
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(EDGE))
                    .pb(px(12.))
                    .child(self.search_box(focused, cx).map(|d| if width < 560. { d.flex_1() } else { d.w(px(280.)) }))
                    .when(width >= CATEGORY_FROM, |d| {
                        d.child(
                            button("filter-category", Kind::Plain, cx)
                                .relative()
                                .max_w(px(220.))
                                .child(self.anchor("filter-category"))
                                .child(div().min_w_0().truncate().when(category.is_none(), |d| d.text_color(t.muted)).child(category.unwrap_or("Kategorie".into())))
                                .child(icon("caret-down").size(px(12.)).text_color(t.muted))
                                .on_click(cx.listener(|this, _, w, cx| this.open_filter("category", w, cx))),
                        )
                    })
                    .child(button("filter", Kind::Plain, cx).child(icon("funnel-simple").size(px(15.)).text_color(if on { t.accent } else { t.muted })).when(room, |b| b.child("Filter")).when(on, |b| b.border_color(alpha(t.accent, 0.5))).tip("Filter").on_click(cx.listener(|this, _, _, cx| {
                        this.list.filter_open ^= true;
                        cx.notify();
                    }))),
            )
    }

    pub fn search_box(&self, focused: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = cx.look().clone();
        let searching = !self.list.filter.search.trim().is_empty();
        box_shell("search", focused, cx)
            .h(px(CONTROL))
            .px(px(9.))
            .child(icon("magnifying-glass").size(px(14.)).text_color(t.muted))
            .child(div().flex_1().min_w_0().child(input(&self.search).appearance(false).px_0().body()))
            .when(searching, |d| d.child(div().id("clear-search").cursor_pointer().text_color(t.muted).hover(|s| s.text_color(t.ink)).child(icon("x").size(px(14.))).on_click(cx.listener(|this, _, w, cx| this.clear_search(w, cx)))))
    }

    fn open_places(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let counts = self.place_counts();
        let c = Place::STATES.iter().enumerate().map(|(i, p)| Choice::new(i.to_string(), self.place_name(p)).icon(p.icon()).detail(counts[i].to_string())).collect();
        let now = Place::STATES.iter().position(|p| *p == self.list.place).map(|i| i.to_string()).unwrap_or_default();
        self.choose("places", c, &now, false, |this, v, w, cx| {
            if let Some(p) = v.parse::<usize>().ok().and_then(|i| Place::STATES.get(i)) {
                this.go_place(p.clone(), w, cx);
            }
        }, window, cx);
    }

    fn column_heads(&self, c: Columns, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let (now, down) = self.list.sort;
        let head = |column: Column, text: &'static str, cx: &mut Context<Self>| {
            let on = now == column;
            div()
                .id(text)
                .group(text)
                .flex()
                .h_full()
                .items_center()
                .gap(px(5.))
                .cursor_pointer()
                .when(on, |d| d.text_color(t.ink))
                .hover(|s| s.text_color(t.ink))
                .when(column == Column::Amount, |d| d.flex_row_reverse())
                .child(meta(text))
                .child(div().when(!on, |d| d.opacity(0.).group_hover(text, |s| s.opacity(0.6))).child(icon(if on && !down { "caret-up" } else { "caret-down" }).size(px(10.))))
                .on_click(cx.listener(move |this, _, _, cx| this.sort_by(column, cx)))
        };
        let cell = |w: f32| div().flex().w(px(w)).h_full().flex_shrink_0();
        div()
            .px(px(INSET))
            .h(px(HEADS))
            .flex()
            .flex_shrink_0()
            .gap(px(BETWEEN))
            .border_b_1()
            .border_color(t.line)
            .rounded_t(px(PANEL - 1.))
            .bg(t.head)
            .text_color(t.muted)
            .child(div().w(px(COL_ICON)).flex_shrink_0())
            .child(div().flex().flex_1().h_full().min_w_0().child(head(Column::What, "Was", cx)))
            .when(c.date, |d| d.child(cell(COL_DATE).child(head(Column::Date, "Datum", cx))))
            .when(c.person, |d| d.child(cell(COL_PERSON).child(head(Column::Person, "Person", cx))))
            .when(c.category, |d| d.child(cell(COL_CATEGORY).child(head(Column::Category, "Kategorie", cx))))
            .when(c.trip, |d| d.child(cell(COL_TRIP).items_center().child(meta("Reise"))))
            .when(c.status, |d| d.child(cell(COL_STATUS).child(head(Column::Status, "Status", cx))))
            .child(cell(COL_AMOUNT).justify_end().child(head(Column::Amount, "Betrag", cx)))
    }

    pub fn render_list(&mut self, width: f32, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let columns = Columns::of(width - 2. * EDGE, self.state.all, self.state.receipts.iter().any(|r| !r.fields.trip.is_empty()));
        let heads = columns.date;
        let words = self.filter_words();
        let filtered = !words.is_empty();
        let searching = !self.list.filter.search.trim().is_empty();
        let empty = self.list.rows.is_empty();
        let rows = self.list.rows.clone();
        let me = cx.entity();
        let list = v_virtual_list(me, "receipts", self.list.sizes.clone(), move |this, range, window, cx| range.map(|i| this.row_at(&rows, i, columns, window, cx)).collect::<Vec<_>>()).track_scroll(&self.list.scroll).size_full();
        div()
            .id("list")
            .key_context("List")
            .track_focus(&self.list_focus)
            .flex()
            .flex_col()
            .size_full()
            .child(self.list_head(width, window, cx))
            .when(self.list.filter_open, |d| d.child(self.filter_panel(width, cx)))
            .when(filtered && !self.list.filter_open, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap(px(8.))
                        .px(px(EDGE))
                        .pb(px(12.))
                        .text_color(t.accent)
                        .child(div().min_w_0().truncate().child(words.join(", ")))
                        .child(div().id("clear-filter").cursor_pointer().child(icon("x").size(px(14.))).on_click(cx.listener(|this, _, _, cx| this.clear_filter(cx))).tip("Filter aufheben")),
                )
            })
            .child(div().flex().flex_col().flex_1().min_h_0().px(px(EDGE)).pb(px(EDGE)).map(|d| if empty { d.child(self.nothing(filtered || searching, cx)) } else {
                // as high as its rows, and not higher than there is room
                let full: f32 = self.list.sizes.iter().map(|s| f32::from(s.height)).sum::<f32>() + if heads { HEADS } else { 0. } + 2.;
                d.child(div().flex().flex_col().flex_1().min_h_0().max_h(px(full)).rounded(px(PANEL)).border_1().border_color(t.line).bg(t.card).when(heads, |d| d.child(self.column_heads(columns, cx))).child(div().relative().flex_1().min_h_0().child(list)))
            }))
            .children(self.several_bar(cx))
            .map(|d| div().size_full().child(d))
    }

    pub fn nothing(&self, narrowed: bool, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let d = div().w_full().flex().flex_col().items_center().justify_center().gap(px(12.)).px(px(EDGE * 2.)).py(px(56.)).rounded(px(PANEL)).border_1().border_dashed().border_color(t.line_strong).text_center().text_color(t.muted);
        if narrowed {
            d.child("Kein Beleg passt dazu.").child(button("show-all", Kind::Plain, cx).child("Alle zeigen").on_click(cx.listener(|this, _, w, cx| {
                this.clear_search(w, cx);
                this.clear_filter(cx);
            })))
        } else {
            match self.list.place {
                Place::All => d.child("Belege hierher ziehen.").child(button("first", Kind::Primary, cx).child("Datei wählen").on_click(cx.listener(|this, _, w, cx| this.choose_files(w, cx)))),
                Place::Turn => d.child("Nichts zu tun."),
                _ => d.child("Keine Belege."),
            }
        }
    }

    fn row_at(&mut self, rows: &[Row], i: usize, columns: Columns, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.look().clone();
        let id = match &rows[i] {
            Row::Group { name, sum } => {
                return div()
                    .flex()
                    .w_full()
                    .h(px(GROUP_H))
                    .items_center()
                    .px(px(INSET))
                    .gap(px(12.))
                    .border_b_1()
                    .border_color(t.line)
                    .bg(t.head)
                    .child(div().flex_1().min_w_0().truncate().strong().child(name.clone()))
                    .child(div().text_color(t.muted).digits().child(format::money(sum.euro, "EUR")))
                    .into_any_element();
            }
            Row::Receipt { id } => id,
        };
        let state = self.state.clone();
        let Some(r) = state.receipt(id) else { return div().into_any_element() };
        let picked = self.list.picked.contains(id);
        let here = self.open.as_ref().or(self.list.at.as_ref()) == Some(id);
        let active = if self.list.picked.is_empty() { here && (self.open.is_some() || self.list_focus.is_focused(window)) } else { picked };
        let (click, tick) = (id.clone(), id.clone());
        let group = SharedString::from(format!("row-{i}"));
        let (tone, _) = self.mark(r);
        let hot = matches!(tone, Tone::Warn | Tone::Bad);
        // the picture of the category gives way to the box for choosing
        let plate = div()
            .id(("tick", i))
            .relative()
            .flex()
            .size(px(COL_ICON))
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .rounded(px(PANEL))
            .border_1()
            .map(|d| if hot { d.bg(t.warn_soft).border_color(t.warn_line).text_color(t.warn) } else { d.bg(t.selected).border_color(transparent_black()).text_color(t.mid) })
            .child(div().map(|d| if picked { d.opacity(0.) } else { d.group_hover(group.clone(), |s| s.opacity(0.)) }).child(icon(category_icon(&r.fields.category)).size(px(18.))))
            .child(div().absolute().inset_0().flex().items_center().justify_center().when(!picked, |d| d.opacity(0.).group_hover(group.clone(), |s| s.opacity(1.))).child(checkbox(picked, cx)))
            .on_click(cx.listener(move |this, _, w, cx| {
                window_focus(&this.list_focus.clone(), w, cx);
                this.select(&tick, false, true, w, cx);
                cx.stop_propagation();
            }));
        let last = !matches!(rows.get(i + 1), Some(Row::Receipt { .. }));
        let day = self.short_day(r);
        let unsent = self.state.unsent.contains(&r.id).then(|| icon("cloud-arrow-up").size(px(14.)).text_color(t.muted));
        let merchant = if r.fields.merchant == r.title() { String::new() } else { r.fields.merchant.clone() };
        let below = if columns.date { merchant } else { [day.clone(), merchant].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ") };
        // the name of a photo is not what it was for, as long as somebody is still finding that out
        let unknown = r.status == Status::Reading && r.fields.what.is_empty() && r.fields.merchant.is_empty();
        let title = div().truncate().line_height(px(19.)).strong().when(unknown, |d| d.text_color(t.muted)).child(if unknown { "Neuer Beleg".to_string() } else { r.title().to_string() });
        let what = div().flex_1().min_w_0().child(title).when(!below.is_empty(), |d| d.child(div().truncate().small().text_color(t.muted).child(below)));
        let cell = |w: f32| div().flex().w(px(w)).flex_shrink_0().items_center().gap(px(8.)).text_color(t.mid);
        let person = self.state.person_name(&r.person).to_string();
        // what the receipt itself says, where the list shows euros
        let original = r.fields.gross.filter(|_| r.is_foreign() && r.euro().is_some()).map(|g| format::money(g, r.currency()));
        let amount = div().flex().flex_col().w(px(COL_AMOUNT)).flex_shrink_0().items_end().child(div().digits().strong().text_size(px(14.5)).child(Self::amount_of(r))).when_some(original, |d, o| d.child(div().small().digits().text_color(t.muted).child(o))).when(!columns.status, |d| d.child(div().small().child(self.status(r, false, cx))));
        div()
            .relative()
            .w_full()
            .h(px(ROW))
            .when(!last, |d| d.child(div().absolute().bottom_0().left_0().right_0().h(px(1.)).bg(t.line)))
            .child(
                div()
                    .id(("receipt", i))
                    .group(group)
                    .flex()
                    .size_full()
                    .items_center()
                    .gap(px(BETWEEN))
                    .px(px(INSET))
                    .when(i + 1 == rows.len(), |d| d.rounded_b(px(PANEL - 1.)))
                    .when(i == 0 && !columns.date, |d| d.rounded_t(px(PANEL - 1.)))
                    .cursor_pointer()
                    .map(|d| if active { d.bg(t.selected) } else { d.hover(|s| s.bg(t.hover)) })
                    .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                        let m = e.modifiers();
                        window_focus(&this.list_focus.clone(), w, cx);
                        this.select(&click, m.shift, m.secondary(cx), w, cx);
                    }))
                    .child(plate)
                    .child(what)
                    .when(columns.date, |d| d.child(cell(COL_DATE).digits().child(day)))
                    .when(columns.person, |d| d.child(cell(COL_PERSON).child(who(&r.person, &person, 20., cx)).child(div().min_w_0().truncate().child(person))))
                    .when(columns.category, |d| d.child(cell(COL_CATEGORY).child(div().min_w_0().truncate().child(self.state.lists.category(&r.fields.category).unwrap_or("").to_string()))))
                    .when(columns.trip, |d| d.child(cell(COL_TRIP).child(div().min_w_0().truncate().child(self.state.trip(&r.fields.trip).map(crate::trips::name).unwrap_or_default()))))
                    .when(columns.status, |d| d.child(cell(COL_STATUS).child(self.status(r, true, cx)).children(unsent)))
                    .child(amount),
            )
            .into_any_element()
    }
}

/// "Jan.", but "Mai" and "Juni" in full.
pub fn short_month(d: NaiveDate) -> String {
    let m = format::MONTHS[d.month0() as usize];
    if m.chars().count() <= 4 { m.into() } else { format!("{}.", m.chars().take(3).collect::<String>()) }
}

fn window_focus(h: &FocusHandle, w: &mut Window, cx: &mut App) {
    w.focus(h, cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn every_open_receipt_has_one_place() {
        let r = |status, person: &str, gross| Receipt { status, person: person.into(), fields: groschen_model::Fields { gross, date: NaiveDate::from_ymd_opt(2027, 1, 5), ..Default::default() }, ..Default::default() };
        // one's own question is one's turn, somebody else's is waited for
        assert!(is_turn(&r(Status::Question, "me", Some(1)), "me") && !is_turn(&r(Status::Question, "other", Some(1)), "me"));
        assert!(is_turn(&r(Status::Open, "other", None), "me") && !is_turn(&r(Status::Open, "me", Some(1)), "me"));
        assert!(!is_turn(&r(Status::Checked, "me", None), "me") && !is_turn(&r(Status::Reading, "me", None), "me"));
        assert_eq!([1, 3, 5, 9].map(|m| short_month(NaiveDate::from_ymd_opt(2027, m, 1).unwrap())), ["Jan.", "März", "Mai", "Sep."]);
    }

    #[::core::prelude::v1::test]
    fn periods_begin_and_end_right() {
        let d = |y, m, d| NaiveDate::from_ymd_opt(y, m, d);
        let today = d(2027, 2, 20).unwrap();
        assert_eq!(Period::ThisMonth.days(today), (d(2027, 2, 1), d(2027, 2, 28)));
        assert_eq!(Period::LastMonth.days(d(2027, 1, 31).unwrap()), (d(2026, 12, 1), d(2026, 12, 31)));
        assert_eq!(Period::ThisQuarter.days(today), (d(2027, 1, 1), d(2027, 3, 31)));
        assert_eq!(Period::LastYear.days(today), (d(2026, 1, 1), d(2026, 12, 31)));
        assert_eq!(Period::ThisQuarter.label(d(2026, 11, 5).unwrap()), "4. Quartal 2026");
        assert_eq!(Period::All.days(today), (None, None));
    }
}
