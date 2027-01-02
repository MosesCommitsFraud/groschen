//! For admins: a month on one page. What is still missing, what it comes to, and everything for the books at once.

use crate::desk::{Desk, Page};
use crate::list::Place;
use crate::theme::{EDGE, Look as _, Type as _};
use crate::ui::*;
use chrono::{Datelike as _, Months, NaiveDate};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_model::overview::{day_of, group, GroupBy};
use groschen_model::{Receipt, Status, format};

const WIDTH: f32 = 1280.;
/// From here on what is missing and the sums stand side by side.
const TWO: f32 = 900.;

#[derive(Default)]
pub struct MonthEnd {
    /// Its first day. None: the one that is probably meant.
    month: Option<NaiveDate>,
}

/// Something that is still missing, and where to do it.
#[derive(Debug, Clone, PartialEq)]
pub struct Gap {
    icon: &'static str,
    pub text: String,
    pub to: To,
}

#[derive(Debug, Clone, PartialEq)]
pub enum To {
    Receipts(&'static str, Vec<String>),
    Trip(String),
    Payouts,
}

fn n(n: usize, one: &str, many: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {many}") }
}

impl Desk {
    /// The last month, which is the one to close, unless nothing was spent in it.
    pub fn month_to_close(&self) -> NaiveDate {
        let this = self.clock.with_day(1).unwrap_or(self.clock);
        let last = this - Months::new(1);
        self.month_end.month.unwrap_or(if self.receipts_of(last).is_empty() { this } else { last })
    }

    fn receipts_of(&self, month: NaiveDate) -> Vec<&Receipt> {
        let day = |r: &Receipt| day_of(r);
        self.state.receipts.iter().filter(|r| r.deleted.is_none() && (day(r).year(), day(r).month()) == (month.year(), month.month())).collect()
    }

    pub fn show_month(&mut self, month: NaiveDate, cx: &mut Context<Self>) {
        self.month_end.month = Some(month);
        cx.notify();
    }

    /// In the order in which it is best done.
    pub fn gaps(&self, month: NaiveDate) -> Vec<Gap> {
        let all = self.receipts_of(month);
        let mut out = vec![];
        let mut receipts = |icon, one: &str, many: &str, place, fits: &dyn Fn(&Receipt) -> bool| {
            let ids: Vec<String> = all.iter().filter(|r| fits(r)).map(|r| r.id.clone()).collect();
            if !ids.is_empty() {
                out.push(Gap { icon, text: n(ids.len(), one, many), to: To::Receipts(place, ids) });
            }
        };
        receipts("hourglass-medium", "Beleg wird noch gelesen", "Belege werden noch gelesen", "Wird gelesen", &|r| r.status == Status::Reading);
        receipts("receipt", "Beleg ohne Betrag oder Datum", "Belege ohne Betrag oder Datum", "Auszufüllen", &|r| r.is_to_fill());
        receipts("question", "Rückfrage ohne Antwort", "Rückfragen ohne Antwort", "Rückfragen", &|r| r.status == Status::Question && !r.is_to_fill());
        receipts("checks", "Beleg zu prüfen", "Belege zu prüfen", "Zu prüfen", &|r| r.status == Status::Open && !r.is_to_fill());
        let counts = |r: &Receipt| r.status != Status::Rejected && r.status != Status::Reading;
        receipts("tag", "Beleg ohne Kategorie", "Belege ohne Kategorie", "Ohne Kategorie", &|r| counts(r) && r.fields.category.is_empty());
        if self.state.lists.cost_centers.iter().any(|c| !c.retired) {
            receipts("hash", "Beleg ohne Kostenstelle", "Belege ohne Kostenstelle", "Ohne Kostenstelle", &|r| counts(r) && r.fields.cost_center.is_empty());
        }
        for t in self.state.trips.iter().filter(|t| t.deleted.is_none() && !t.status.is_closed() && (t.end.year(), t.end.month()) == (month.year(), month.month())) {
            out.push(Gap { icon: "suitcase-rolling", text: format!("Reise „{}“ zu prüfen", crate::trips::name(t)), to: To::Trip(t.id.clone()) });
        }
        // receipts and what trips of the month are worth
        let trips: Vec<&str> = self.state.trips.iter().filter(|t| (t.end.year(), t.end.month()) == (month.year(), month.month())).map(|t| t.id.as_str()).collect();
        let due: i64 = self.dues().iter().flat_map(|d| d.payout.receipts.iter().chain(&d.payout.trips)).filter(|(id, _)| trips.contains(&id.as_str()) || all.iter().any(|r| r.id == *id)).map(|(_, c)| c).sum();
        if due > 0 {
            out.push(Gap { icon: "hand-coins", text: format!("{} geprüft und nicht ausgezahlt", format::money(due, "EUR")), to: To::Payouts });
        }
        out
    }

    pub fn fill_gap(&mut self, to: To, window: &mut Window, cx: &mut Context<Self>) {
        match to {
            To::Receipts(name, ids) => {
                self.clear_search(window, cx);
                self.clear_filter(cx);
                self.go_place(Place::These(name, ids), window, cx);
            }
            To::Trip(id) => {
                self.go(Page::Trips, window, cx);
                self.show_trip(Some(id), window, cx);
            }
            To::Payouts => self.go(Page::Payouts, window, cx),
        }
    }

    pub fn render_month_end(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let month = self.month_to_close();
        let all = self.receipts_of(month);
        let gaps = self.gaps(month);
        let next = month + Months::new(1);
        let later = next > self.clock;
        let turn = div()
            .flex()
            .items_center()
            .gap(px(2.))
            .child(icon_button("month-back", "caret-left", "Monat davor", cx).on_click(cx.listener(move |this, _, _, cx| this.show_month(month - Months::new(1), cx))))
            .child(div().w(px(124.)).text_center().strong().child(format::month(month)))
            .child(disabled(icon_button("month-on", "caret-right", "Monat danach", cx), later).when(!later, |b| b.on_click(cx.listener(move |this, _, _, cx| this.show_month(next, cx)))));
        let head = self.page_head("Monatsabschluss", "", cx).child(turn);
        let page = div().flex().flex_col().flex_1().min_h_0().w_full().bg(t.surface).child(head);
        let selection = self.month_selection(month);
        if all.is_empty() && selection.trips.is_empty() {
            return page.child(div().flex().flex_1().items_center().justify_center().text_color(t.muted).child(format!("Keine Belege im {}", format::month(month))));
        }
        let rows: Vec<_> = gaps.iter().enumerate().map(|(i, g)| {
            let to = g.to.clone();
            div().child(
                div()
                    .id(("gap", i))
                    .flex()
                    .h(px(44.))
                    .items_center()
                    .gap(px(12.))
                    .px(px(16.))
                    .cursor_pointer()
                    .tab_index(0)
                    .role(Role::Button)
                    .hover(|s| s.bg(t.hover))
                    .focus_visible(|s| s.bg(t.selected))
                    .child(icon(g.icon).text_color(t.warn))
                    .child(div().flex_1().min_w_0().truncate().child(g.text.clone()))
                    .child(icon("caret-right").size(px(12.)).text_color(t.faint))
                    .on_click(cx.listener(move |this, _, w, cx| this.fill_gap(to.clone(), w, cx))),
            )
        }).collect();
        let missing = if rows.is_empty() {
            card(vec![div().flex().h(px(44.)).items_center().gap(px(12.)).px(px(16.)).child(icon("check-circle").text_color(t.accent)).child("Alles erledigt")], cx)
        } else {
            card(rows, cx)
        };
        // the same numbers as in the files
        let sum = groschen_export::total(&selection);
        let line = |what: String, count: String, cents: i64| div().flex().h(px(40.)).items_center().gap(px(12.)).px(px(16.)).child(div().flex_1().min_w_0().truncate().child(what)).child(div().text_color(t.muted).child(count)).child(div().w(px(110.)).text_right().digits().child(format::money(cents, "EUR")));
        let spent: Vec<&Receipt> = all.iter().copied().filter(|r| r.status != Status::Rejected).collect();
        let people = group(&spent, GroupBy::Person, &self.state.lists, &self.state.trips, |p| self.state.person_name(p).to_string());
        let mut sums: Vec<_> = people.iter().map(|g| line(g.name.clone(), n(g.sum.count, "Beleg", "Belege"), g.sum.euro)).collect();
        if !selection.trips.is_empty() {
            sums.push(line("Pauschalen".into(), n(selection.trips.len(), "Reise", "Reisen"), sum.allowance));
        }
        if sum.by_company != 0 {
            sums.push(line("davon Firma bezahlt".into(), String::new(), sum.by_company).text_color(t.muted));
        }
        sums.push(line("Erstattung".into(), String::new(), sum.refund).strong());
        let part = |name: &'static str, body: Div| div().flex().flex_col().gap(px(12.)).child(div().title().child(name)).child(body);
        let two = self.width(window) >= TWO;
        let save = button("month-save", if gaps.is_empty() { Kind::Primary } else { Kind::Plain }, cx).child(icon("export")).child("PDF und Excel speichern").on_click(cx.listener(move |this, _, w, cx| this.export_month(month, w, cx)));
        // what it comes to at a glance, before who spent it
        let figures = div()
            .flex()
            .flex_wrap()
            .gap(px(20.))
            .child(stat("month-spent", "Ausgaben", format::money(spent.iter().filter_map(|r| r.euro()).sum(), "EUR"), n(spent.len(), "Beleg", "Belege"), cx).w_auto().min_w(px(200.)))
            .child(stat("month-refund", "Erstattung", format::money(sum.refund, "EUR"), n(people.len(), "Person", "Personen"), cx).w_auto().min_w(px(200.)))
            .child(stat("month-trips", "Pauschalen", format::money(sum.allowance, "EUR"), n(selection.trips.len(), "Reise", "Reisen"), cx).w_auto().min_w(px(200.)));
        let half = |d: Div| if two { d.flex_1().min_w_0() } else { d.w_full() };
        page.child(
            div().id("month-end").flex_1().min_h_0().overflow_y_scroll().child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(24.))
                    .max_w(px(WIDTH))
                    .px(px(EDGE))
                    .pt(px(4.))
                    .pb(px(28.))
                    .child(figures)
                    .child(div().flex().map(|d| if two { d.items_start() } else { d.flex_col() }).gap(px(24.)).child(half(part("Was noch fehlt", missing))).child(half(part("Summen", card(sums, cx)))))
                    .child(div().flex().justify_end().child(save)),
            ),
        )
    }
}
