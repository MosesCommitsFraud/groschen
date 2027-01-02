//! Settings › Nutzung: how many receipts come in and how, who fills them in, and what they take. The large figure and
//! the chart on top, then the sums, what they consist of, and a table.

use crate::desk::Desk;
use crate::list::short_month;
use crate::theme::{Look as _, PANEL, Type as _, alpha};
use crate::ui::*;
use chrono::{Datelike, Days, Months, NaiveDate};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_model::overview::local_day;
use groschen_model::{Receipt, Source, format};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Span {
    #[default]
    Days,
    Months,
}

#[derive(Default)]
pub struct Usage {
    span: Span,
    /// Amounts instead of numbers.
    money: bool,
    /// By model instead of by person.
    by_model: bool,
    /// The bar the pointer is at.
    at: Option<usize>,
}

const DAYS: u64 = 30;
const MONTHS: u32 = 12;
const PLOT: f32 = 148.;
/// Below this width the chart stands under the figure.
const BESIDE: f32 = 620.;

#[derive(Clone, Debug, Default, PartialEq)]
struct Bar {
    name: String,
    count: usize,
    euro: i64,
}

/// The days or months up to today, by when a receipt was entered, and the receipts in them.
fn bars<'a>(all: impl Iterator<Item = &'a Receipt>, span: Span, today: NaiveDate) -> (NaiveDate, Vec<Bar>, Vec<&'a Receipt>) {
    let month = |d: NaiveDate| d.year() * 12 + d.month0() as i32;
    let (first, mut bars) = match span {
        Span::Days => {
            let first = today - Days::new(DAYS - 1);
            (first, first.iter_days().take(DAYS as usize).map(|d| Bar { name: format::date(d), ..Default::default() }).collect::<Vec<_>>())
        }
        Span::Months => {
            let first = today.with_day(1).unwrap_or(today) - Months::new(MONTHS - 1);
            (first, (0..MONTHS).map(|i| Bar { name: format::month(first + Months::new(i)), ..Default::default() }).collect())
        }
    };
    let mut of = vec![];
    for r in all.filter(|r| r.deleted.is_none()) {
        let day = local_day(r.created);
        if day < first || day > today {
            continue;
        }
        let i = if span == Span::Days { (day - first).num_days() } else { (month(day) - month(first)) as i64 };
        if let Some(b) = bars.get_mut(i as usize) {
            b.count += 1;
            b.euro += r.euro().unwrap_or(0);
            of.push(r);
        }
    }
    (first, bars, of)
}

/// How it came in, one of [`WAYS`].
fn way(r: &Receipt) -> usize {
    match r.files.first().map(|f| f.kind.as_str()) {
        None => 3,
        Some("application/pdf") => 1,
        Some("text/xml") => 2,
        Some(_) => 0,
    }
}

const WAYS: [&str; 4] = ["Foto", "PDF", "E-Rechnung", "Ohne Datei"];
const SOURCES: [&str; 4] = ["KI", "E-Rechnung und Kassencode", "Vorgabe", "Von Hand"];

fn source(s: Source) -> usize {
    match s {
        Source::Ai => 0,
        Source::Exact => 1,
        Source::Preset => 2,
        Source::Person => 3,
    }
}

fn bytes(r: &Receipt) -> u64 {
    r.files.iter().flat_map(|f| f.parts()).map(|p| p.1).sum()
}

impl Desk {
    pub fn usage_choices(&self, cx: &mut Context<Self>) -> Div {
        let (me, u) = (cx.entity(), &self.settings.usage);
        let other = me.clone();
        let spans = segments("usage-span", &["30 Tage", "12 Monate"], u.span as usize, move |i, _, cx| me.update(cx, |this, cx| {
            (this.settings.usage.span, this.settings.usage.at) = (if i == 0 { Span::Days } else { Span::Months }, None);
            cx.notify();
        }), cx);
        let what = segments("usage-what", &["Belege", "Beträge"], u.money as usize, move |i, _, cx| other.update(cx, |this, cx| {
            this.settings.usage.money = i == 1;
            cx.notify();
        }), cx);
        div().flex().flex_shrink_0().gap(px(8.)).child(spans).child(what)
    }

    pub fn part_usage(&self, width: f32, cx: &mut Context<Self>) -> Vec<Div> {
        let t = cx.look().clone();
        let u = &self.settings.usage;
        let (first, bars, of) = bars(self.state.receipts.iter(), u.span, self.today());
        let n = of.len();
        let euro: i64 = of.iter().filter_map(|r| r.euro()).sum();
        let space: u64 = of.iter().map(|r| bytes(r)).sum();
        let read = of.iter().filter(|r| r.reading.done.is_some() && !r.reading.model.is_empty()).count();
        let beside = width >= BESIDE;

        let (large, below) = if u.money { (format::money(euro, "EUR"), format!("aus {n} {}", if n == 1 { "Beleg" } else { "Belegen" })) } else { (n.to_string(), if n == 1 { "Beleg eingetragen".to_string() } else { "Belege eingetragen".into() }) };
        let figure = div().flex_shrink_0().when(beside, |d| d.w(px(200.))).child(div().text_size(px(34.)).line_height(px(42.)).strong().digits().child(large)).child(div().text_color(t.muted).child(below));
        let chart = self.usage_chart(&bars, first, cx);
        let top = div().flex().gap(px(28.)).map(|d| if beside { d.items_start() } else { d.flex_col() }).child(figure).child(chart.flex_1().min_w_0());

        let sum = |name: &str, value: String| div().flex().flex_col().gap(px(3.)).flex_1().min_w(px(110.)).child(div().small().text_color(t.muted).child(name.to_string())).child(div().text_size(px(17.)).line_height(px(24.)).digits().child(value));
        let sums = panel(cx).px(px(20.)).py(px(16.)).child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(16.))
                .child(sum("Dateien", of.iter().map(|r| r.files.len()).sum::<usize>().to_string()))
                .child(sum("Platz", format::size(space)))
                .child(sum("Von der KI gelesen", read.to_string()))
                .child(sum(if u.money { "Belege" } else { "Summe" }, if u.money { n.to_string() } else { format::money(euro, "EUR") }))
                .child(sum("Im Schnitt", format::money(if n > 0 { euro / n as i64 } else { 0 }, "EUR"))),
        );
        if n == 0 {
            return vec![top, sums];
        }

        let (mut ways, mut sources) = ([0u64; 4], [0u64; 4]);
        for r in &of {
            ways[way(r)] += 1;
            r.marks.values().for_each(|m| sources[source(m.source)] += 1);
        }
        let parts = div().flex().gap(px(32.)).when(!beside, |d| d.flex_col()).child(shares("So kommen sie an", &WAYS, &ways, cx)).child(shares("Wer die Felder ausfüllt", &SOURCES, &sources, cx));
        vec![top, sums, parts, self.usage_table(&of, beside, cx)]
    }

    /// Plain bars like those of the overview. What is under the pointer stands in the line above them.
    fn usage_chart(&self, bars: &[Bar], first: NaiveDate, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let u = &self.settings.usage;
        let value = |b: &Bar| if u.money { b.euro } else { b.count as i64 };
        let most = bars.iter().map(value).max().unwrap_or(0).max(1);
        let at = u.at.filter(|i| bars.get(*i).is_some_and(|b| b.count > 0));
        let info = at.and_then(|i| bars.get(i)).map(|b| div().flex().gap(px(12.)).small().digits().child(b.name.clone()).child(div().text_color(t.muted).child(format!("{} {}", b.count, if b.count == 1 { "Beleg" } else { "Belege" }))).child(div().text_color(t.muted).child(format::money(b.euro, "EUR"))));
        let columns = bars.iter().enumerate().map(|(i, b)| {
            let v = value(b);
            let high = if v > 0 { (v as f32 / most as f32 * PLOT).max(2.) } else { 0. };
            let color = if at.is_some_and(|a| a != i) { alpha(t.coin(), 0.35) } else { t.coin() };
            div().id(("usage-bar", i)).flex().flex_1().h_full().min_w_0().items_end().justify_center().px(px(1.5)).aria_label(format!("{}: {}", b.name, b.count)).child(div().w_full().max_w(px(28.)).h(px(high)).bg(color)).on_hover(cx.listener(move |this, over: &bool, _, cx| {
                let u = &mut this.settings.usage;
                u.at = if *over { Some(i) } else if u.at == Some(i) { None } else { return };
                cx.notify();
            }))
        });
        let ends = match u.span {
            Span::Days => [format::date(first), format::date(self.today())],
            Span::Months => [first, self.today()].map(|d| format!("{} {}", short_month(d), d.year())),
        };
        div()
            .flex()
            .flex_col()
            .child(div().h(px(22.)).children(info))
            .child(div().flex().h(px(PLOT + 1.)).border_b_1().border_color(t.line_strong).children(columns))
            .child(div().flex().justify_between().pt(px(8.)).text_color(t.muted).children(ends.map(|e| div().meta().text_size(px(10.5)).font_weight(FontWeight::NORMAL).child(e))))
    }

    fn usage_table(&self, of: &[&Receipt], roomy: bool, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        // one's own receipts are all of one person
        let choice = self.state.all;
        let by_model = self.settings.usage.by_model || !choice;
        let mut groups: BTreeMap<String, (usize, u64, i64)> = BTreeMap::new();
        for r in of {
            let name = if !by_model { self.state.person_name(&r.person).to_string() } else if r.reading.done.is_some() && !r.reading.model.is_empty() { r.reading.model.clone() } else { "Ohne KI".into() };
            let g = groups.entry(name).or_default();
            *g = (g.0 + 1, g.1 + bytes(r), g.2 + r.euro().unwrap_or(0));
        }
        let mut groups: Vec<_> = groups.into_iter().collect();
        groups.sort_by_key(|(_, g)| std::cmp::Reverse(g.0));
        let most = groups.first().map_or(1, |g| g.1.0).max(1);
        let me = cx.entity();
        let cell = |w: f32| div().w(px(w)).flex_shrink_0().flex().justify_end().digits();
        let line = || div().flex().items_center().gap(px(16.)).px(px(20.));
        let head = line().h(px(36.)).bg(t.head).rounded_t(px(PANEL - 1.)).text_color(t.muted).child(div().flex().flex_1().child(meta(if by_model { "Modell" } else { "Person" }))).child(cell(60.).child(meta("Belege"))).when(roomy, |d| d.child(cell(90.).child(meta("Platz")))).child(cell(110.).child(meta("Betrag")));
        let rows = groups.into_iter().map(|(name, (n, space, euro))| {
            let bar = div().w_full().max_w(px(200.)).h(px(2.)).child(div().h_full().w(relative((n as f32 / most as f32).max(0.03))).bg(t.coin()));
            line().min_h(px(48.)).border_t_1().border_color(t.line).child(div().flex().flex_col().gap(px(5.)).flex_1().min_w_0().child(div().truncate().child(name)).child(bar)).child(cell(60.).child(n.to_string())).when(roomy, |d| d.child(cell(90.).text_color(t.muted).child(format::size(space)))).child(cell(110.).child(format::money(euro, "EUR")))
        });
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(div().flex().items_center().min_h(px(28.)).child(div().flex_1().strong().child("Aufschlüsselung")).when(choice, |d| {
                d.child(segments("usage-by", &["Person", "Modell"], by_model as usize, move |i, _, cx| me.update(cx, |this, cx| {
                    this.settings.usage.by_model = i == 1;
                    cx.notify();
                }), cx))
            }))
            .child(panel(cx).child(head).children(rows))
    }
}

/// One bar made of its parts, from strong to pale, and below it what they are.
fn shares(title: &'static str, names: &[&'static str; 4], values: &[u64; 4], cx: &App) -> Div {
    let t = cx.look();
    let total = values.iter().sum::<u64>().max(1);
    let color = |i: usize| alpha(t.coin(), [1., 0.62, 0.38, 0.2][i]);
    let there = || (0..4).filter(|i| values[*i] > 0);
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .flex_1()
        .min_w_0()
        .child(div().strong().child(title))
        .child(div().flex().h(px(8.)).w_full().gap(px(2.)).children(there().map(|i| div().h_full().min_w(px(3.)).flex_basis(px(0.)).flex_grow(values[i] as f32).bg(color(i)))))
        .child(div().flex().flex_col().gap(px(5.)).children(there().map(|i| {
            div().flex().items_center().gap(px(8.)).child(div().size(px(8.)).flex_shrink_0().bg(color(i))).child(div().flex_1().min_w_0().truncate().child(names[i])).child(div().digits().text_color(t.muted).child(format!("{}\u{a0}%", (values[i] * 100 + total / 2) / total)))
        })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use groschen_model::{Fields, FileRef};

    #[::core::prelude::v1::test]
    fn receipts_fall_into_the_days_and_months_they_were_entered() {
        let at = |m, d| NaiveDate::from_ymd_opt(2027, m, d).unwrap().and_hms_opt(12, 0, 0).unwrap().and_utc().timestamp();
        let r = |m, d, gross| Receipt { created: at(m, d), fields: Fields { gross: Some(gross), ..Default::default() }, ..Default::default() };
        let mut gone = r(3, 31, 5);
        gone.deleted = Some(1);
        let all = [r(3, 31, 100), r(3, 31, 50), r(3, 2, 7), r(3, 1, 9), r(4, 1, 1), gone];
        let today = NaiveDate::from_ymd_opt(2027, 3, 31).unwrap();
        let (first, days, of) = bars(all.iter(), Span::Days, today);
        assert_eq!((first, days.len(), of.len()), (NaiveDate::from_ymd_opt(2027, 3, 2).unwrap(), 30, 3));
        assert_eq!((days[0].count, days[29].count, days[29].euro), (1, 2, 150));
        let (first, months, of) = bars(all.iter(), Span::Months, today);
        assert_eq!((first, months.len(), of.len()), (NaiveDate::from_ymd_opt(2026, 4, 1).unwrap(), 12, 4));
        assert_eq!((months[11].count, months[11].euro, months[11].name.as_str()), (4, 166, "März 2027"));
    }

    #[::core::prelude::v1::test]
    fn the_first_file_says_how_it_came() {
        let r = |kind: &str| Receipt { files: vec![FileRef { kind: kind.into(), ..Default::default() }], ..Default::default() };
        assert_eq!([way(&r("image/heic")), way(&r("application/pdf")), way(&r("text/xml")), way(&Receipt::default())], [0, 1, 2, 3]);
    }
}
