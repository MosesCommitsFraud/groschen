//! The receipts: searched, filtered, grouped, added up. Two lines per receipt beside an open one, columns when the
//! list has the window to itself.

use crate::desk::Desk;
use crate::popup::Choice;
use crate::theme::{BAR, CONTROL, EDGE, Look as _, Type as _, alpha};
use crate::ui::*;
use chrono::{Datelike, Months, NaiveDate};
use gpui_kit::component::input::Input;
use gpui_kit::component::{VirtualListScrollHandle, v_virtual_list};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_model::overview::{self, Filter, GroupBy, Sum};
use groschen_model::{HintKind, Receipt, Status, format};
use std::collections::BTreeSet;
use std::rc::Rc;

pub enum Row {
    Group { name: String, sum: Sum },
    /// Id of the receipt, and whether another one follows in the same group.
    Receipt { id: String, more: bool },
}

pub struct ListState {
    pub filter: Filter,
    pub period: Period,
    pub by: GroupBy,
    pub filter_open: bool,
    pub rows: Rc<Vec<Row>>,
    sizes: Rc<Vec<Size<Pixels>>>,
    pub sum: Sum,
    /// Chosen together. Empty while there is only the open one.
    pub picked: BTreeSet<String>,
    /// Where a selection with Shift begins.
    from: Option<String>,
    pub scroll: VirtualListScrollHandle,
    wide: bool,
}

impl Default for ListState {
    fn default() -> Self {
        Self { filter: Filter::default(), period: Period::All, by: GroupBy::default(), filter_open: false, rows: Rc::default(), sizes: Rc::default(), sum: Sum::default(), picked: BTreeSet::new(), from: None, scroll: VirtualListScrollHandle::new(), wide: false }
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
    fn days(self, today: NaiveDate) -> (Option<NaiveDate>, Option<NaiveDate>) {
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

const GROUP_H: f32 = 36.;
const TWO_LINES: f32 = 54.;
const ONE_LINE: f32 = 38.;
const DAY_W: f32 = 34.;

/// Widths of the columns when there is room for them: date, category, person, state, amount.
struct Columns {
    category: bool,
    person: bool,
    merchant: bool,
    /// Only where there is something in another currency.
    original: bool,
}

const COL_DATE: f32 = 96.;
const COL_CATEGORY: f32 = 150.;
const COL_PERSON: f32 = 140.;
const COL_STATUS: f32 = 130.;
const COL_ORIGINAL: f32 = 100.;
const COL_AMOUNT: f32 = 110.;

impl Desk {
    /// Works out anew which rows there are.
    pub fn arrange(&mut self, cx: &mut Context<Self>) {
        let s = self.state.clone();
        let l = &mut self.list;
        let today = self.clock;
        (l.filter.from, l.filter.until) = l.period.days(today);
        let mut shown: Vec<&Receipt> = s.receipts.iter().filter(|r| l.filter.fits(r, &s.lists, s.person_name(&r.person))).collect();
        overview::sort(&mut shown);
        l.sum = overview::sum(shown.iter().copied());
        let mut rows = vec![];
        for g in overview::group(&shown, l.by, &s.lists, &s.trips, |p| s.person_name(p).to_string()) {
            rows.push(Row::Group { name: g.name, sum: g.sum });
            let last = g.receipts.len() - 1;
            rows.extend(g.receipts.iter().enumerate().map(|(i, r)| Row::Receipt { id: r.id.clone(), more: i < last }));
        }
        l.rows = Rc::new(rows);
        let there: BTreeSet<&str> = shown.iter().map(|r| r.id.as_str()).collect();
        l.picked.retain(|p| there.contains(p.as_str()));
        self.measure_rows();
        cx.notify();
    }

    fn measure_rows(&mut self) {
        let l = &mut self.list;
        let row = if l.wide { ONE_LINE } else { TWO_LINES };
        l.sizes = Rc::new(l.rows.iter().map(|r| size(px(0.), px(if matches!(r, Row::Group { .. }) { GROUP_H } else { row }))).collect());
    }

    /// The receipts in the order they are listed.
    pub fn listed(&self) -> Vec<String> {
        self.list.rows.iter().filter_map(|r| match r { Row::Receipt { id, .. } => Some(id.clone()), _ => None }).collect()
    }

    /// What an action on the list is about: the selection, or else the open receipt.
    pub fn chosen_receipts(&self) -> Vec<String> {
        if self.list.picked.is_empty() { self.open.iter().cloned().collect() } else { self.listed().into_iter().filter(|i| self.list.picked.contains(i)).collect() }
    }

    /// Up and down, with Shift to choose several.
    pub fn step(&mut self, by: isize, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        let all = self.listed();
        if all.is_empty() {
            return;
        }
        let now = self.open.as_ref().or(self.list.from.as_ref()).and_then(|o| all.iter().position(|i| i == o));
        let to = match now {
            Some(i) => i.saturating_add_signed(by).min(all.len() - 1),
            None if by < 0 => all.len() - 1,
            None => 0,
        };
        self.select(&all[to].clone(), extend, false, window, cx);
        self.reveal(&all[to]);
    }

    pub fn reveal(&self, id: &str) {
        if let Some(i) = self.list.rows.iter().position(|r| matches!(r, Row::Receipt { id: r, .. } if r == id)) {
            // with its heading, when it is the first one below it
            let i = if i > 0 && matches!(self.list.rows[i - 1], Row::Group { .. }) { i - 1 } else { i };
            self.list.scroll.scroll_to_item(i, ScrollStrategy::Nearest);
        }
    }

    /// A click on a receipt: alone, from the last one to here (`extend`), or one more (`toggle`).
    pub fn select(&mut self, id: &str, extend: bool, toggle: bool, window: &mut Window, cx: &mut Context<Self>) {
        let start = self.list.from.clone().or(self.open.clone());
        if extend && let Some(start) = start {
            let all = self.listed();
            if let (Some(a), Some(b)) = (all.iter().position(|i| *i == start), all.iter().position(|i| i == id)) {
                self.list.picked = all[a.min(b)..=a.max(b)].iter().cloned().collect();
            }
            self.list.from = Some(start);
            self.open(Some(id.into()), window, cx);
        } else if toggle {
            if self.list.picked.is_empty() {
                self.list.picked.extend(self.open.clone());
            }
            if !self.list.picked.remove(id) {
                self.list.picked.insert(id.into());
            }
            self.list.from = Some(id.into());
        } else {
            self.list.picked.clear();
            self.list.from = Some(id.into());
            self.open(Some(id.into()), window, cx);
        }
        if self.list.picked.len() == 1 && self.list.picked.first() == self.open.as_ref() {
            self.list.picked.clear();
        }
        cx.notify();
    }

    /// What is worth saying about a receipt in the list. Nothing about an ordinary open one.
    fn remark(&self, r: &Receipt, cx: &App) -> Option<(Hsla, String)> {
        let t = cx.look();
        if self.state.failures.iter().any(|f| f.target == r.id) {
            return Some((t.danger, "Nicht übernommen".into()));
        }
        if r.status != Status::Open {
            return Some(match self.standing(r, cx) {
                (c, _) if !r.reading.problem.is_empty() => (c, "Wartet auf die KI".into()),
                s => s,
            });
        }
        let hint = r.hints.iter().find(|h| h.kind.is_warning()).map(|h| match h.kind {
            HintKind::Duplicate => "Doppelt?",
            HintKind::Missing => "Angabe fehlt",
            _ => "Bitte prüfen",
        });
        hint.or(r.doubts().next().map(|_| "Unsicher")).or(r.euro().is_none().then_some("Ohne Betrag")).map(|h| (t.warn, h.to_string()))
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
        w.extend(f.status.map(|s| s.label().to_string()));
        if self.list.period != Period::All {
            w.push(self.list.period.label(self.clock));
        }
        w.extend(f.category.as_ref().map(|c| s.lists.category(c).unwrap_or(c).to_string()));
        w.extend(f.person.as_ref().map(|p| s.person_name(p).to_string()));
        w.extend(f.trip.as_ref().and_then(|t| s.trip(t)).map(|t| t.title.clone()));
        w.extend(f.project.clone());
        w.extend(f.cost_center.as_ref().and_then(|c| s.lists.cost_center(c)));
        if f.attention {
            w.push("Auffällige".into());
        }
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
            "status" => (any("Jeder Status", Status::ALL.iter().enumerate().map(|(i, s)| Choice::new(i.to_string(), s.label())).collect()), f.status.and_then(|s| Status::ALL.iter().position(|x| *x == s)).map(|i| i.to_string())),
            "period" => (Period::ALL.iter().enumerate().map(|(i, p)| Choice::new(i.to_string(), p.label(today))).collect(), Period::ALL.iter().position(|p| *p == self.list.period).map(|i| i.to_string())),
            "category" => (any("Jede Kategorie", s.lists.categories.iter().map(|c| Choice::new(&c.id, &c.name)).collect()), f.category.clone()),
            "person" => (any("Alle Personen", s.people.iter().map(|p| Choice::new(&p.id, &p.name)).collect()), f.person.clone()),
            "trip" => (any("Jede Reise", s.trips.iter().map(|t| Choice::new(&t.id, &t.title)).collect()), f.trip.clone()),
            "cost" => (any("Jede Kostenstelle", s.lists.cost_centers.iter().map(|c| Choice::new(&c.id, c.label())).collect()), f.cost_center.clone()),
            "project" => {
                let names: BTreeSet<&String> = s.receipts.iter().map(|r| &r.fields.project).filter(|p| !p.is_empty()).collect();
                (any("Jedes Projekt", names.into_iter().map(|p| Choice::new(p, p)).collect()), f.project.clone())
            }
            _ => (GroupBy::ALL.iter().enumerate().filter(|(_, g)| **g != GroupBy::Person || self.state.all).map(|(i, g)| Choice::new(i.to_string(), g.label())).collect(), GroupBy::ALL.iter().position(|g| *g == self.list.by).map(|i| i.to_string())),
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
                    "status" => f.status = i.and_then(|i| Status::ALL.get(i).copied()),
                    "period" => this.list.period = i.and_then(|i| Period::ALL.get(i).copied()).unwrap_or_default(),
                    "category" => f.category = text,
                    "person" => f.person = text,
                    "trip" => f.trip = text,
                    "cost" => f.cost_center = text,
                    "project" => f.project = text,
                    _ => {
                        this.list.by = i.and_then(|i| GroupBy::ALL.get(i).copied()).unwrap_or_default();
                        this.prefs.group = i.unwrap_or(0);
                        this.prefs.save();
                    }
                }
                this.arrange(cx);
            },
            window,
            cx,
        );
    }

    fn filter_panel(&self, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let (f, s) = (&self.list.filter, &self.state);
        let select = |which: &'static str, label: &str, value: Option<String>, cx: &mut Context<Self>| {
            let key = format!("filter-{which}");
            let set = value.is_some();
            div().flex().flex_1().min_w(px(150.)).child(
                field_shell(SharedString::from(key.clone()), false, false, cx)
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
        let attention = f.attention;
        div()
            .flex()
            .flex_wrap()
            .gap(px(6.))
            .px(px(EDGE))
            .py(px(12.))
            .border_b_1()
            .border_color(t.line)
            .child(select("status", "Status", f.status.map(|s| s.label().into()), cx))
            .child(select("period", "Zeitraum", period, cx))
            .child(select("category", "Kategorie", f.category.as_ref().map(|c| s.lists.category(c).unwrap_or(c).into()), cx))
            .when(s.all, |d| d.child(select("person", "Person", f.person.as_ref().map(|p| s.person_name(p).into()), cx)))
            .child(select("trip", "Reise", f.trip.as_ref().and_then(|i| s.trip(i)).map(|t| t.title.clone()), cx))
            .child(select("project", "Kunde oder Projekt", f.project.clone(), cx))
            .child(select("cost", "Kostenstelle", f.cost_center.as_ref().and_then(|c| s.lists.cost_center(c)), cx))
            .child(
                div().flex().flex_1().min_w(px(150.)).child(
                    div()
                        .id("attention")
                        .flex()
                        .h(px(CONTROL))
                        .px(px(9.))
                        .gap(px(8.))
                        .items_center()
                        .cursor_pointer()
                        .tab_index(0)
                        .rounded(px(crate::theme::RADIUS))
                        .border_1()
                        .border_color(transparent_black())
                        .focus_visible(|s| s.border_color(t.accent))
                        .child(checkbox(attention, cx))
                        .child("Nur auffällige")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.list.filter.attention ^= true;
                            this.arrange(cx);
                        })),
                ),
            )
    }

    // ---- drawing

    pub fn render_list(&mut self, width: f32, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let wide = width >= 640.;
        if wide != self.list.wide {
            self.list.wide = wide;
            self.measure_rows();
        }
        let columns = Columns { merchant: width >= 760., category: width >= 900., person: self.state.all && width >= 700., original: width >= 1000. && self.state.receipts.iter().any(|r| r.is_foreign()) };
        let words = self.filter_words();
        let filtered = !words.is_empty();
        let searching = !self.list.filter.search.trim().is_empty();
        let empty = self.list.rows.is_empty();
        let focused = self.search.read(cx).focus_handle(cx).is_focused(window);
        let on = self.list.filter_open || filtered;
        let bar = div()
            .flex()
            .h(px(BAR))
            .flex_shrink_0()
            .items_center()
            .gap(px(4.))
            .pl(px(EDGE))
            .pr(px(EDGE - 7.))
            .border_b_1()
            .border_color(t.line)
            .child(
                field_shell("search", focused, false, cx)
                    .flex_1()
                    .max_w(px(420.))
                    .child(icon("magnifying-glass").text_color(t.muted))
                    .child(div().flex_1().min_w_0().child(Input::new(&self.search).appearance(false).px_0().body()))
                    .when(searching, |d| d.child(div().id("clear-search").cursor_pointer().text_color(t.muted).child(icon("x").size(px(14.))).on_click(cx.listener(|this, _, w, cx| this.clear_search(w, cx))))),
            )
            .child(div().flex_1().max_w(px(if wide { 10_000. } else { 0. })))
            .child(icon_button("filter", "funnel-simple", "Filter", cx).when(on, |b| b.text_color(t.accent).bg(alpha(t.accent, 0.1))).on_click(cx.listener(|this, _, _, cx| {
                this.list.filter_open ^= true;
                cx.notify();
            })))
            .child(icon_button("filter-group", "rows", format!("Gruppieren nach {}", self.list.by.label()), cx).relative().child(self.anchor("filter-group")).on_click(cx.listener(|this, _, w, cx| this.open_filter("group", w, cx))))
            .child(icon_button("export-list", "export", "Zusammenstellen", cx).on_click(cx.listener(|this, _, w, cx| {
                // everything that is listed; a selection has its own button
                this.list.picked.clear();
                this.export_list(w, cx)
            })));
        let rows = self.list.rows.clone();
        let me = cx.entity();
        let list = v_virtual_list(me, "receipts", self.list.sizes.clone(), move |this, range, window, cx| range.map(|i| this.row_at(&rows[i], i, wide, &columns, window, cx)).collect::<Vec<_>>()).track_scroll(&self.list.scroll).size_full();
        div()
            .id("list")
            .key_context("List")
            .track_focus(&self.list_focus)
            .flex()
            .flex_col()
            .size_full()
            .bg(t.surface)
            .child(bar)
            .when(self.list.filter_open, |d| d.child(self.filter_panel(cx)))
            .when(filtered && !self.list.filter_open, |d| {
                d.child(
                    div()
                        .flex()
                        .h(px(34.))
                        .flex_shrink_0()
                        .items_center()
                        .gap(px(8.))
                        .px(px(EDGE))
                        .border_b_1()
                        .border_color(t.line)
                        .text_color(t.accent)
                        .child(div().flex_1().min_w_0().truncate().child(words.join(", ")))
                        .child(div().id("clear-filter").cursor_pointer().child(icon("x").size(px(14.))).on_click(cx.listener(|this, _, _, cx| this.clear_filter(cx))).tip("Filter aufheben")),
                )
            })
            .child(div().relative().flex_1().min_h_0().map(|d| if empty { d.child(self.nothing(filtered || searching, cx)) } else { d.child(list) }))
            .children(self.several_bar(cx))
            .child(self.list_foot(cx))
            .map(|d| div().size_full().child(d))
    }

    fn nothing(&self, narrowed: bool, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let d = div().size_full().flex().flex_col().items_center().justify_center().gap(px(12.)).px(px(EDGE * 2.)).text_center().text_color(t.muted);
        if narrowed {
            d.child("Kein Beleg passt dazu.").child(button("show-all", Kind::Plain, cx).child("Alle zeigen").on_click(cx.listener(|this, _, w, cx| {
                this.clear_search(w, cx);
                this.clear_filter(cx);
            })))
        } else {
            d.child("Belege hierher ziehen.").child(button("first", Kind::Primary, cx).child("Datei wählen").on_click(cx.listener(|this, _, w, cx| this.choose_files(w, cx))))
        }
    }

    /// Number and sum of what is listed, or of the selection.
    fn list_foot(&self, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let several = !self.list.picked.is_empty();
        let sum = if several { overview::sum(self.state.receipts.iter().filter(|r| self.list.picked.contains(&r.id))) } else { self.list.sum };
        let count = match (several, sum.count) {
            (true, n) => format!("{n} ausgewählt"),
            (_, 1) => "1 Beleg".into(),
            (_, n) => format!("{n} Belege"),
        };
        div()
            .flex()
            .h(px(BAR))
            .flex_shrink_0()
            .items_center()
            .gap(px(12.))
            .px(px(EDGE))
            .border_t_1()
            .border_color(t.line)
            .when(several, |d| d.child(div().id("unpick").ml(px(-2.)).cursor_pointer().text_color(t.muted).child(icon("x")).on_click(cx.listener(|this, _, _, cx| {
                this.list.picked.clear();
                cx.notify();
            })).tip("Auswahl aufheben")))
            .child(div().flex_1().min_w_0().truncate().text_color(if several { t.ink } else { t.muted }).child(count))
            .when(sum.open != 0 && sum.open != sum.euro, |d| d.child(div().text_color(t.muted).digits().child(format!("offen {}", format::money(sum.open, "EUR")))))
            .child(div().strong().digits().child(format::money(sum.euro, "EUR")))
    }

    fn row_at(&mut self, row: &Row, i: usize, wide: bool, columns: &Columns, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.look().clone();
        match row {
            Row::Group { name, sum } => div()
                .flex()
                .w_full()
                .h(px(GROUP_H))
                .items_end()
                .pb(px(7.))
                .px(px(EDGE))
                .gap(px(12.))
                .border_b_1()
                .border_color(t.line)
                .child(div().flex_1().min_w_0().truncate().strong().child(name.clone()))
                .child(div().text_color(t.muted).digits().child(format::money(sum.euro, "EUR")))
                .into_any_element(),
            Row::Receipt { id, more } => {
                let state = self.state.clone();
                let Some(r) = state.receipt(id) else { return div().into_any_element() };
                let several = !self.list.picked.is_empty();
                let picked = self.list.picked.contains(id);
                let active = if several { picked } else { self.open.as_ref() == Some(id) };
                let (click, tick) = (id.clone(), id.clone());
                let group = SharedString::from(format!("row-{i}"));
                let tick = div()
                    .id(("tick", i))
                    .absolute()
                    .left(px(EDGE - 6.))
                    .top_0()
                    .bottom_0()
                    .w(px(28.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(!picked, |d| d.opacity(0.).group_hover(group.clone(), |s| s.opacity(1.)))
                    .child(checkbox(picked, cx))
                    .on_click(cx.listener(move |this, _, w, cx| {
                        this.select(&tick, false, true, w, cx);
                        cx.stop_propagation();
                    }));
                let base = div()
                    .id(("receipt", i))
                    .group(group.clone())
                    .relative()
                    .flex()
                    .w_full()
                    .items_center()
                    .px(px(EDGE))
                    .cursor_default()
                    .map(|d| if active { d.bg(t.selected) } else { d.hover(|s| s.bg(t.hover)) })
                    .on_click(cx.listener(move |this, e: &ClickEvent, w, cx| {
                        let m = e.modifiers();
                        window_focus(&this.list_focus.clone(), w, cx);
                        this.select(&click, m.shift, m.secondary(cx), w, cx);
                    }));
                let line = more.then_some(t.line);
                let hide_day = |d: Div| if picked { d.opacity(0.) } else { d.group_hover(group.clone(), |s| s.opacity(0.)) };
                let row = if wide { self.one_line(base, r, columns, hide_day, cx) } else { self.two_lines(base, r, hide_day, cx) };
                row.child(tick).when_some(line.filter(|_| !active), |d, c| d.child(div().absolute().left(px(EDGE)).right(px(EDGE)).bottom_0().h(px(1.)).bg(c))).into_any_element()
            }
        }
    }

    /// The name of a photo is not what it was for, as long as somebody is still finding that out.
    fn title_of(r: &Receipt, cx: &App) -> Div {
        let unknown = r.status == Status::Reading && r.fields.what.is_empty() && r.fields.merchant.is_empty();
        div().flex_1().min_w_0().truncate().when(unknown, |d| d.text_color(cx.look().muted)).child(if unknown { "Neuer Beleg".to_string() } else { r.title().to_string() })
    }

    /// What the receipt itself says, where the list shows euros.
    fn original(r: &Receipt) -> Option<String> {
        r.fields.gross.filter(|_| r.is_foreign() && r.euro().is_some()).map(|g| format::money(g, r.currency()))
    }

    fn mark(&self, r: &Receipt, cx: &App) -> Option<Div> {
        self.remark(r, cx).map(|(color, text)| div().flex().items_center().gap(px(6.)).min_w_0().child(dot(color)).child(div().truncate().child(text)))
    }

    fn two_lines(&self, base: Stateful<Div>, r: &Receipt, day: impl Fn(Div) -> Div, cx: &App) -> Stateful<Div> {
        let t = cx.look();
        let d = overview::day_of(r);
        let month = self.list.by == GroupBy::Month;
        let under = if month { ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"][d.weekday().num_days_from_monday() as usize].to_string() } else { format::MONTHS[d.month0() as usize].chars().take(3).collect() };
        let who = self.state.all.then(|| self.state.person_name(&r.person).to_string()).filter(|n| !n.is_empty());
        let second = [who, Some(r.fields.merchant.clone()).filter(|m| !m.is_empty() && m != r.title())].into_iter().flatten().collect::<Vec<_>>().join(", ");
        let second = if second.is_empty() { self.state.lists.category(&r.fields.category).unwrap_or("").to_string() } else { second };
        base.h(px(TWO_LINES))
            .child(day(div().w(px(DAY_W)).flex_shrink_0().child(div().digits().child(d.day().to_string())).child(div().small().text_color(t.muted).child(under))))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().flex().gap(px(12.)).child(Self::title_of(r, cx)).child(div().digits().child(Self::amount_of(r))))
                    .child(
                        div()
                            .flex()
                            .gap(px(12.))
                            .small()
                            .text_color(t.muted)
                            .pt(px(1.))
                            .child(div().flex_1().min_w_0().truncate().child(second))
                            .when(self.state.unsent.contains(&r.id), |d| d.child(icon("cloud-arrow-up").size(px(14.))))
                            .children(self.mark(r, cx))
                            .children(Self::original(r).map(|o| div().digits().child(o))),
                    ),
            )
    }

    fn one_line(&self, base: Stateful<Div>, r: &Receipt, c: &Columns, day: impl Fn(Div) -> Div, cx: &App) -> Stateful<Div> {
        let t = cx.look();
        let d = overview::day_of(r);
        let cell = |w: f32, text: String| div().w(px(w)).flex_shrink_0().truncate().text_color(t.muted).child(text);
        base.h(px(ONE_LINE))
            .gap(px(16.))
            .child(day(div().w(px(COL_DATE)).flex_shrink_0().digits().text_color(t.muted).child(format::date(d))))
            .child(Self::title_of(r, cx))
            .when(c.merchant, |x| x.child(div().flex_1().min_w_0().truncate().text_color(t.muted).child(if r.title() == r.fields.merchant { String::new() } else { r.fields.merchant.clone() })))
            .when(c.person, |x| x.child(cell(COL_PERSON, self.state.person_name(&r.person).into())))
            .when(c.category, |x| x.child(cell(COL_CATEGORY, self.state.lists.category(&r.fields.category).unwrap_or("").into())))
            .child(div().w(px(COL_STATUS)).flex_shrink_0().flex().items_center().gap(px(8.)).text_color(t.muted).children(self.mark(r, cx)).when(self.state.unsent.contains(&r.id), |d| d.child(icon("cloud-arrow-up").size(px(14.)))))
            .when(c.original, |x| x.child(div().w(px(COL_ORIGINAL)).flex_shrink_0().text_right().text_color(t.muted).digits().children(Self::original(r))))
            .child(div().w(px(COL_AMOUNT)).flex_shrink_0().text_right().digits().child(Self::amount_of(r)))
    }
}

fn window_focus(h: &FocusHandle, w: &mut Window, cx: &mut App) {
    w.focus(h, cx);
}

#[cfg(test)]
mod tests {
    use super::*;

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
