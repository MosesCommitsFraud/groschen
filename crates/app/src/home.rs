//! The overview: what is still open, what there is to do, and what was spent. The open sum stands alone and large as
//! on the phone; the chart and the table below it are one card.

use crate::coin::rolling;
use crate::desk::{Desk, Page};
use crate::list::{Period, Place, short_month};
use crate::theme::{EDGE, Look as _, PANEL, Type as _, alpha};
use crate::ui::*;
use chrono::{Datelike, Days, Months, NaiveDate};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_model::overview::{GroupBy, day_of, group, sum};
use groschen_model::{Receipt, Status, format};
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Span {
    #[default]
    Month,
    Year,
}

#[derive(Default)]
pub struct Home {
    span: Span,
    /// One of `BY`.
    by: usize,
    /// The bar the pointer is at.
    at: Option<usize>,
}

const BY: [GroupBy; 3] = [GroupBy::Category, GroupBy::Trip, GroupBy::Person];
/// The widest the page gets.
const WIDE: f32 = 1080.;
/// From the frame of a card to what stands in it.
const INSET: f32 = 20.;
const ROW: f32 = 40.;
const PLOT: f32 = 112.;
const BAR: f32 = 24.;
/// Receipts named beside a bar; the others are only counted.
const NAMED: usize = 5;

/// A day or a month: its name and what was spent, the largest first.
#[derive(Clone, Debug, PartialEq)]
struct Slot<'a> {
    from: NaiveDate,
    name: String,
    euro: i64,
    receipts: Vec<&'a Receipt>,
}

fn slots<'a>(receipts: &[&'a Receipt], span: Span, today: NaiveDate) -> Vec<Slot<'a>> {
    let first = today.with_day(1).unwrap_or(today);
    let slot = |from: NaiveDate, until: NaiveDate, name: String| {
        let mut of: Vec<&Receipt> = receipts.iter().copied().filter(|r| (from..until).contains(&day_of(r)) && r.status != Status::Rejected && r.euro().is_some()).collect();
        of.sort_by_key(|r| (std::cmp::Reverse(r.euro()), &r.id));
        Slot { from, name, euro: of.iter().filter_map(|r| r.euro()).sum(), receipts: of }
    };
    match span {
        Span::Month => first.iter_days().take_while(|d| d.month() == first.month()).map(|d| slot(d, d + Days::new(1), format!("{}. {}", d.day(), format::month(d)))).collect(),
        Span::Year => (0..12).map(|m| first - Months::new(first.month0()) + Months::new(m)).map(|d| slot(d, d + Months::new(1), format::month(d))).collect(),
    }
}

fn panel(cx: &App) -> Div {
    let t = cx.look();
    div().flex().flex_col().w_full().min_w_0().rounded(px(PANEL)).border_1().border_color(t.line).bg(t.card)
}

fn receipts(n: usize) -> String {
    if n == 1 { "1 Beleg".into() } else { format!("{n} Belege") }
}

impl Desk {
    fn span(&self) -> Period {
        if self.home.span == Span::Month { Period::ThisMonth } else { Period::ThisYear }
    }

    pub fn render_home(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let w = self.width(window).min(WIDE);
        if self.state.receipts.iter().all(|r| r.deleted.is_some()) {
            return div().flex_1().w_full().px(px(EDGE)).pt(px(32.)).child(self.nothing(false, cx));
        }
        div().flex_1().min_h_0().w_full().flex().flex_col().child(
            div().id("home").size_full().overflow_y_scroll().child(
                div().flex().flex_col().w_full().max_w(px(WIDE)).mx_auto().px(px(EDGE)).pt(px(32.)).pb(px(48.)).gap(px(36.)).child(self.still_open(cx)).children(self.to_do(cx)).child(self.spent(w, cx)),
            ),
        )
    }

    /// What is still to be paid back.
    fn still_open(&self, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let there = || self.state.receipts.iter().filter(|r| r.deleted.is_none());
        let (open, checked) = (sum(there()).open, sum(there().filter(|r| r.status == Status::Checked)).open);
        let below = match (open, checked) {
            (0, _) => "nichts mehr offen".to_string(),
            (_, 0) => "noch offen".to_string(),
            (a, b) if a == b => "noch offen, alles geprüft".to_string(),
            _ => format!("noch offen, davon {} geprüft", format::money(checked, "EUR")),
        };
        let queue = self.to_review().len();
        let pays = self.pages().contains(&Page::Payouts) && !self.dues().is_empty();
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(div().flex_1().min_w_0().child(div().text_size(px(40.)).line_height(px(48.)).strong().child(rolling("open", &format::money(open, "EUR"), 48.))).child(div().digits().text_color(t.muted).child(below)))
            .when(pays, |d| d.child(button("pay", Kind::Plain, cx).child("Auszahlen").on_click(cx.listener(|this, _, w, cx| this.go(Page::Payouts, w, cx)))))
            .when(queue > 0, |d| d.child(button("review", Kind::Plain, cx).child(format!("{} prüfen", receipts(queue))).on_click(cx.listener(|this, _, w, cx| this.start_review(w, cx)))))
    }

    /// Whoever sits here has to act on these. First what there is to do, and then for what, as on the phone.
    fn to_do(&self, cx: &mut Context<Self>) -> Option<Div> {
        let t = cx.look().clone();
        let mut due: Vec<&Receipt> = self.state.receipts.iter().filter(|r| self.is_at(r, &Place::Turn)).collect();
        due.sort_by_key(|r| (r.status != Status::Question, day_of(r), &r.id));
        let (n, waiting) = (due.len(), self.waiting());
        if n + waiting == 0 {
            return None;
        }
        let row = |id: SharedString, first: bool, last: bool| {
            div()
                .id(id)
                .flex()
                .w_full()
                .min_h(px(56.))
                .px(px(INSET))
                .py(px(8.))
                .gap(px(14.))
                .items_center()
                .when(!first, |d| d.border_t_1().border_color(t.line))
                .when(first, |d| d.rounded_t(px(PANEL - 1.)))
                .when(last, |d| d.rounded_b(px(PANEL - 1.)))
                .cursor_pointer()
                .tab_index(0)
                .role(Role::Button)
                .hover(|s| s.bg(t.hover))
                .focus_visible(|s| s.bg(t.selected))
        };
        let words = |first: String, second: String| div().flex_1().min_w_0().child(div().truncate().strong().child(first)).when(!second.is_empty(), |d| d.child(div().truncate().small().text_color(t.muted).child(second)));
        let on = || icon("caret-right").size(px(12.)).text_color(t.faint);
        let shown = n.min(5);
        let rows = due.iter().take(5).enumerate().map(|(i, r)| {
            let id = r.id.clone();
            row(format!("due-{}", r.id).into(), i == 0 && waiting == 0, i + 1 == shown)
                .child(icon(category_icon(&r.fields.category)).size(px(18.)).text_color(t.muted))
                .child(words(self.why(r), [r.title().to_string(), self.short_day(r)].join(", ")))
                .children(r.euro().map(|e| div().digits().flex_shrink_0().child(format::money(e, "EUR"))))
                .child(on())
                .on_click(cx.listener(move |this, _, w, cx| this.go_to_receipt(id.clone(), w, cx)))
        });
        let people = (waiting > 0).then(|| {
            let text = if waiting == 1 { "1 Person möchte Zugang".to_string() } else { format!("{waiting} Personen möchten Zugang") };
            row("due-people".into(), true, n == 0).child(icon("users").size(px(18.)).text_color(t.muted)).child(words(text, String::new())).child(on()).on_click(cx.listener(|this, _, w, cx| this.go(Page::People, w, cx)))
        });
        let all = (n > 5).then(|| button("due-all", Kind::Quiet, cx).child(format!("Alle {n}")).on_click(cx.listener(|this, _, w, cx| this.go_place(Place::Turn, w, cx))));
        Some(div().flex().flex_col().gap(px(12.)).child(div().flex().items_center().child(div().flex_1().title().child("Du bist dran")).children(all)).child(panel(cx).children(people).children(rows)))
    }

    /// What somebody has to do with a receipt, in the words of whoever asks.
    fn why(&self, r: &Receipt) -> String {
        if r.status == Status::Question && !r.question.is_empty() {
            return r.question.clone();
        }
        if r.is_to_fill() {
            return "Ausfüllen".into();
        }
        if let Some((f, doubt)) = r.doubts().next() {
            return format!("{}: {doubt}", f.label());
        }
        r.hints.iter().find(|h| h.kind.is_warning()).map_or("Prüfen".into(), |h| h.text.clone())
    }

    /// Bars for the days or months, and below them, in the same card, what it was for.
    fn spent(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let me = cx.entity();
        let there: Vec<&Receipt> = self.state.receipts.iter().filter(|r| r.deleted.is_none()).collect();
        let slots = slots(&there, self.home.span, self.clock);
        let total: i64 = slots.iter().map(|s| s.euro).sum();
        let most = slots.iter().map(|s| s.euro).max().unwrap_or(0).max(1);
        let year = self.home.span == Span::Year;
        let spans = segments("span", &["Monat", "Jahr"], self.home.span as usize, move |i, _, cx| me.update(cx, |this, cx| {
            (this.home.span, this.home.at) = (if i == 0 { Span::Month } else { Span::Year }, None);
            cx.notify();
        }), cx);
        let n = slots.len();
        // where nothing was spent there is nothing to point at
        let at = self.home.at.filter(|&i| slots.get(i).is_some_and(|s| s.euro > 0));
        let ends = [slots.first(), slots.last()].map(|s| s.map_or(String::new(), |s| if year { format!("{} {}", short_month(s.from), s.from.year()) } else { format::date(s.from) }));
        let bars = slots.iter().enumerate().map(|(i, s)| {
            let high = if s.euro > 0 { (s.euro as f32 / most as f32 * PLOT).max(2.) } else { 0. };
            let color = if at.is_some_and(|a| a != i) { alpha(t.coin(), 0.35) } else { t.coin() };
            div()
                .id(("slot", i))
                .relative()
                .flex()
                .flex_1()
                .h_full()
                .min_w_0()
                .items_end()
                .justify_center()
                .px(px(1.5))
                .aria_label(format!("{}: {}", s.name, format::money(s.euro, "EUR")))
                .child(div().w_full().max_w(px(BAR)).bg(color).with_animation(("bar", i + 100 * year as usize), Animation::new(Duration::from_millis(420)).with_easing(crate::theme::glide), move |d, x| d.h(px(high * x))))
                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                    let to = if *over { Some(i) } else if this.home.at == Some(i) { None } else { return };
                    this.home.at = to;
                    cx.notify();
                }))
        });
        let tip = at.and_then(|i| Some((i, slots.get(i)?))).map(|(i, s)| {
            let left = (i as f32 + 0.5) / n as f32;
            let more = s.receipts.len().saturating_sub(NAMED);
            let line = |name: String, euro: i64| div().flex().gap(px(20.)).small().child(div().flex_1().min_w_0().truncate().text_color(t.muted).child(name)).child(div().flex_shrink_0().digits().child(format::money(euro, "EUR")));
            let card = floating(cx)
                .absolute()
                .bottom(px(PLOT + 8.))
                .w(px(240.))
                .px(px(12.))
                .py(px(10.))
                .gap(px(4.))
                .child(div().flex().pb(px(2.)).gap(px(20.)).strong().child(div().flex_1().min_w_0().truncate().child(s.name.clone())).when(s.receipts.len() > 1, |d| d.child(div().digits().child(format::money(s.euro, "EUR")))))
                .children(s.receipts.iter().take(NAMED).map(|r| line(r.title().to_string(), r.euro().unwrap_or(0))))
                .when(more > 0, |d| d.child(line(format!("{more} weitere"), s.receipts.iter().skip(NAMED).filter_map(|r| r.euro()).sum())));
            // beside the bar, towards the side with more room
            deferred(div().absolute().bottom_0().left(relative(left)).w(px(0.)).child(if left < 0.5 { card.left(px(16.)) } else { card.right(px(16.)) })).with_priority(2)
        });
        let empty = total == 0;
        panel(cx)
            .child(
                div()
                    .flex()
                    .items_start()
                    .px(px(INSET))
                    .pt(px(16.))
                    .child(div().flex_1().min_w_0().child(div().text_color(t.muted).child(format!("Ausgaben {}", self.span().label(self.clock)))).child(div().pt(px(2.)).text_size(px(22.)).line_height(px(30.)).digits().child(format::money(total, "EUR"))))
                    .child(spans),
            )
            .child(div().relative().flex().mx(px(INSET)).mt(px(24.)).h(px(PLOT + 1.)).border_b_1().border_color(t.line_strong).children(bars).children(tip))
            .child(div().flex().justify_between().px(px(INSET)).pt(px(8.)).pb(px(18.)).text_color(t.muted).children(ends.map(|e| div().meta().text_size(px(10.5)).font_weight(FontWeight::NORMAL).child(e))))
            .when(!empty, |d| d.child(self.parts(width, cx)))
    }

    /// The same sum as above by what it was for, whose trip it was or who spent it.
    fn parts(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let (from, until) = self.span().days(self.clock);
        let of: Vec<&Receipt> = self.state.receipts.iter().filter(|r| r.deleted.is_none() && r.status != Status::Rejected && Some(day_of(r)) >= from && Some(day_of(r)) <= until).collect();
        let total = sum(of.iter().copied()).euro.max(1);
        let many = if self.state.all { 3 } else { 2 };
        let by = self.home.by.min(many - 1);
        let groups = group(&of, BY[by], &self.state.lists, &self.state.trips, |p| self.state.person_name(p).to_string());
        let tabs = ["Kategorie", "Reise", "Person"].into_iter().take(many).enumerate().map(|(i, l)| {
            let on = i == by;
            div().id(("by", i)).cursor_pointer().tab_index(0).role(Role::Tab).text_color(if on { t.ink } else { t.faint }).hover(|s| s.text_color(t.ink)).focus_visible(|s| s.text_color(t.accent)).child(meta(l)).on_click(cx.listener(move |this, _, _, cx| {
                this.home.by = i;
                cx.notify();
            }))
        });
        let roomy = width >= 560.;
        let cell = |w: f32| div().w(px(w)).flex_shrink_0().flex().justify_end().digits();
        let line = || div().flex().h(px(ROW)).items_center().gap(px(16.)).px(px(INSET)).border_t_1().border_color(t.line);
        div()
            .flex()
            .flex_col()
            .child(line().h(px(36.)).bg(t.head).text_color(t.muted).child(div().flex().flex_1().gap(px(16.)).children(tabs)).when(roomy, |d| d.child(cell(70.).child(meta("Belege"))).child(cell(70.).child(meta("Anteil")))).child(cell(100.).child(meta("Betrag"))))
            .children(groups.into_iter().filter(|g| g.sum.count > 0).map(|g| {
                let share = (g.sum.euro * 100 + total / 2) / total;
                line().child(div().flex_1().min_w_0().truncate().child(g.name)).when(roomy, |d| d.child(cell(70.).text_color(t.muted).child(g.sum.count.to_string())).child(cell(70.).text_color(t.muted).child(format!("{share} %")))).child(cell(100.).child(format::money(g.sum.euro, "EUR")))
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn bars_add_up_to_the_month_and_the_year() {
        let r = |m, d, gross| Receipt { fields: groschen_model::Fields { gross: Some(gross), date: NaiveDate::from_ymd_opt(2027, m, d), ..Default::default() }, ..Default::default() };
        let all = [r(2, 1, 500), r(2, 28, 100), r(3, 1, 900), r(2, 28, 700), r(12, 31, 1)];
        let all: Vec<&Receipt> = all.iter().collect();
        // whatever day it is, also one that not every month has
        let today = NaiveDate::from_ymd_opt(2027, 2, 10).unwrap();
        let month = slots(&all, Span::Month, today);
        assert_eq!((month.len(), month[0].euro, month[27].euro, month[27].name.as_str()), (28, 500, 800, "28. Februar 2027"));
        assert_eq!(month[27].receipts.iter().map(|r| r.fields.gross.unwrap()).collect::<Vec<_>>(), [700, 100]);
        let year = slots(&all, Span::Year, NaiveDate::from_ymd_opt(2027, 12, 31).unwrap());
        assert_eq!((year.len(), year[1].euro, year[2].euro, year[11].euro), (12, 1300, 900, 1));
    }
}
