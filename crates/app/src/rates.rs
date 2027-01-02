//! For admins: what is paid per day and night of a trip, by place. The table comes with the server; what is changed here
//! applies to everybody.

use crate::desk::Desk;
use crate::theme::{BAR, CONTROL, EDGE, Look as _, PANEL, Type as _, glide};
use crate::trips::labelled;
use crate::ui::*;
use chrono::{Datelike, NaiveDate};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_client::link::proto::Admin;
use groschen_model::{Rate, format};

const INSET: f32 = 16.;
const CODE: f32 = 110.;
const FROM: f32 = 100.;
const SUM: f32 = 112.;
const EDITOR: Pixels = px(400.);

/// Which columns there is room for, and how wide the sums are.
#[derive(Clone, Copy)]
struct Columns {
    code: bool,
    from: bool,
    sum: f32,
}

impl Columns {
    fn of(width: f32) -> Self {
        Self { code: width >= 720., from: width >= 860., sum: if width < 620. { 64. } else { SUM } }
    }
}

/// What the editor is about.
#[derive(Clone, Debug, PartialEq)]
pub enum Open {
    /// The one for this place from this day on.
    Known(String, NaiveDate),
    /// The same place from a later day on.
    Next(String),
    /// A place that is not in the table.
    New,
}

pub struct RatesPage {
    /// None: the present one.
    year: Option<i32>,
    search: Entity<InputState>,
    open: Option<Open>,
    name: Entity<InputState>,
    place: Entity<InputState>,
    /// 24 hours, more than 8 hours, a night.
    sums: [Entity<InputState>; 3],
    from: NaiveDate,
    until: Option<NaiveDate>,
    problem: Option<String>,
    saving: bool,
    _subs: Vec<Subscription>,
}

impl RatesPage {
    pub fn new(window: &mut Window, cx: &mut Context<Desk>) -> Self {
        let mut subs = vec![];
        let mut field = |hint: &'static str, cx: &mut Context<Desk>| {
            let i = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
            subs.push(cx.subscribe_in(&i, window, |this, _, e: &InputEvent, window, cx| match e {
                InputEvent::PressEnter { .. } => this.save_rate(window, cx),
                _ => cx.notify(),
            }));
            i
        };
        let (name, place, sums) = (field("Frankreich – Paris", cx), field("FR-PARIS", cx), [field("0,00", cx), field("0,00", cx), field("0,00", cx)]);
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Ort suchen"));
        subs.push(cx.subscribe(&search, |_, _, _: &InputEvent, cx| cx.notify()));
        Self { year: None, search, open: None, name, place, sums, from: NaiveDate::default(), until: None, problem: None, saving: false, _subs: subs }
    }

    #[cfg(test)]
    pub fn inputs(&self) -> (&Entity<InputState>, &[Entity<InputState>; 3], &Option<String>) {
        (&self.name, &self.sums, &self.problem)
    }

    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }
}

/// Those that apply at some time in a year, the own country first.
fn shown<'a>(all: &'a [Rate], year: i32, search: &str) -> Vec<&'a Rate> {
    let q = search.trim().to_lowercase();
    let mut l: Vec<_> = all.iter().filter(|r| r.from.year() <= year && r.until.is_none_or(|u| u.year() >= year) && r.name.to_lowercase().contains(&q)).collect();
    l.sort_by_cached_key(|r| (!r.place.is_empty(), r.name.to_lowercase(), r.from));
    l
}

impl Desk {
    fn rates_year(&self) -> i32 {
        self.rates.year.unwrap_or(self.clock.year())
    }

    fn rate(&self, place: &str, from: Option<NaiveDate>) -> Option<&Rate> {
        self.state.rates.iter().filter(|r| r.place == place && from.is_none_or(|f| f == r.from)).max_by_key(|r| r.from)
    }

    pub fn open_rate(&mut self, open: Open, window: &mut Window, cx: &mut Context<Self>) {
        let old = match &open {
            Open::Known(place, from) => self.rate(place, Some(*from)),
            Open::Next(place) => self.rate(place, None),
            Open::New => None,
        }
        .cloned();
        // somebody else has just deleted it
        if old.is_none() && open != Open::New {
            return;
        }
        let next_year = NaiveDate::from_ymd_opt(self.clock.year() + 1, 1, 1).unwrap_or(self.clock);
        let p = &mut self.rates;
        (p.from, p.until) = match (&open, &old) {
            (Open::Known(..), Some(r)) => (r.from, r.until),
            // never the same day as the one it follows
            (Open::Next(_), Some(r)) => (next_year.max(r.from.succ_opt().unwrap_or(r.from)), None),
            _ => (NaiveDate::from_ymd_opt(self.clock.year(), 1, 1).unwrap_or(self.clock), None),
        };
        let old = old.unwrap_or_default();
        let sum = |v| if open == Open::New { String::new() } else { format::amount(v, "EUR") };
        let values = [(&p.name, old.name.clone()), (&p.place, old.place.clone()), (&p.sums[0], sum(old.full)), (&p.sums[1], sum(old.part)), (&p.sums[2], sum(old.night))];
        for (i, v) in values {
            i.update(cx, |i, cx| i.set_value(v, window, cx));
        }
        let first = if open == Open::New { p.name.clone() } else { p.sums[0].clone() };
        (p.open, p.problem) = (Some(open), None);
        first.update(cx, |i, cx| i.focus(window, cx));
        cx.notify();
    }

    /// False when none is open.
    pub fn close_rate(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let was = self.rates.open.take().is_some();
        self.rates.problem = None;
        window.focus(&self.focus, cx);
        cx.notify();
        was
    }

    /// What the fields say, or what is wrong with them.
    fn typed_rate(&self, cx: &App) -> Result<Rate, String> {
        let p = &self.rates;
        let text = |i: &Entity<InputState>| i.read(cx).value().trim().to_string();
        let (name, place) = (text(&p.name), text(&p.place).to_uppercase());
        if name.is_empty() {
            return Err("Der Ort fehlt.".into());
        }
        if p.open == Some(Open::New) {
            if place.is_empty() || !place.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                return Err("Das Kürzel besteht aus Buchstaben, Ziffern und Strichen, etwa FR-PARIS.".into());
            }
            if let Some(r) = self.rate(&place, None) {
                return Err(format!("Das Kürzel {place} gehört schon zu {}.", r.name));
            }
        }
        if let (Some(Open::Next(place)), from) = (&p.open, p.from)
            && self.rate(place, Some(from)).is_some()
        {
            return Err(format!("Ab {} gibt es schon einen Satz.", format::date(from)));
        }
        if p.until.is_some_and(|u| u < p.from) {
            return Err("Der Satz endet vor seinem Beginn.".into());
        }
        let mut sums = [0; 3];
        for (i, label) in ["24 Stunden", "Über 8 Stunden", "Übernachtung"].into_iter().enumerate() {
            sums[i] = format::parse_amount(&text(&p.sums[i]), "EUR").filter(|v| *v >= 0).ok_or(format!("{label}: Das ist kein Betrag."))?;
        }
        Ok(Rate { place, name, from: p.from, until: p.until, full: sums[0], part: sums[1], night: sums[2] })
    }

    fn save_rate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.rates.saving || self.rates.open.is_none() {
            return;
        }
        match self.typed_rate(cx) {
            Ok(rate) => self.send_rate(Admin::SetRate { rate }, "Gespeichert", window, cx),
            Err(e) => self.rates.problem = Some(e),
        }
        cx.notify();
    }

    /// The editor stays open until the server has taken it, so nothing typed is lost.
    fn send_rate(&mut self, a: Admin, done: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        (self.rates.saving, self.rates.problem) = (true, None);
        let client = self.client.clone();
        let sent = self.rates.open.clone();
        cx.spawn_in(window, async move |this, cx| {
            let r = client.admin(a).await;
            this.update_in(cx, |this, w, cx| {
                this.rates.saving = false;
                let same = this.rates.open == sent;
                match r {
                    Ok(()) => {
                        this.say(done, cx);
                        if same {
                            this.close_rate(w, cx);
                        }
                    }
                    Err(e) if same => this.rates.problem = Some(e.to_string()),
                    Err(e) => this.say(e.to_string(), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // ---- drawing

    fn rate_row(&self, r: &Rate, twice: bool, i: usize, last: bool, c: Columns, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = cx.look().clone();
        let me = Open::Known(r.place.clone(), r.from);
        let on = self.rates.open.as_ref() == Some(&me);
        // "Frankreich – Paris": the country leads, the town says which part of it
        let (land, town) = r.name.split_once(" – ").map_or((r.name.clone(), String::new()), |(a, b)| (a.into(), b.to_string()));
        let sum = |v: i64, first: bool| cell(c.sum, true).child(if c.sum < SUM { format::amount(v, "EUR") } else { format::money(v, "EUR") }).map(|d| if first { d.strong() } else { d.text_color(t.mid) });
        div()
            .id(("rate", i))
            .flex()
            .items_center()
            .gap(px(16.))
            .h(px(46.))
            .px(px(INSET))
            .when(!last, |d| d.border_b_1().border_color(t.line))
            .cursor_pointer()
            .tab_index(0)
            .focus_visible(|s| s.bg(t.selected))
            .map(|d| if on { d.bg(t.selected) } else { d.hover(|s| s.bg(t.hover)) })
            .child(div().flex().flex_1().min_w_0().gap(px(8.)).child(div().truncate().strong().child(land)).when(!town.is_empty(), |d| d.child(div().truncate().text_color(t.muted).child(town))).when(twice && !c.from, |d| d.child(div().flex_shrink_0().digits().text_color(t.muted).child(format!("ab {}", format::date(r.from))))))
            .when(c.code, |d| d.child(cell(CODE, false).child(div().meta().text_color(t.muted).child(if r.place.is_empty() { "DE".to_string() } else { r.place.clone() }))))
            .when(c.from, |d| d.child(cell(FROM, false).digits().text_color(t.mid).child(format::date(r.from))))
            .child(sum(r.full, true))
            .child(sum(r.part, false))
            .child(sum(r.night, false))
            .when(c.code, |d| d.child(icon("caret-right").size(px(12.)).text_color(t.faint)))
            .on_click(cx.listener(move |this, _, w, cx| this.open_rate(me.clone(), w, cx)))
    }

    /// What applies at home, large: that is what nearly every trip is about.
    fn home_rate(&self, r: &Rate, wide: bool, cx: &mut Context<Self>) -> Div {
        let one = |i: usize, name: &'static str, note: &'static str, v: i64, cx: &mut Context<Self>| {
            let (t, me) = (cx.look().clone(), Open::Known(r.place.clone(), r.from));
            stat(("home-rate", i), name, format::money(v, "EUR"), if wide { note } else { "" }, cx).min_w_0().cursor_pointer().hover(|s| s.border_color(t.line_strong)).on_click(cx.listener(move |this, _, w, cx| this.open_rate(me.clone(), w, cx)))
        };
        div()
            .flex()
            .flex_shrink_0()
            .gap(px(if wide { 14. } else { 8. }))
            .child(one(0, if wide { "Ganzer Tag" } else { "24 Std." }, "24 Stunden unterwegs", r.full, cx))
            .child(one(1, if wide { "An- und Abreise" } else { "Über 8 Std." }, "oder mehr als 8 Stunden", r.part, cx))
            .child(one(2, if wide { "Übernachtung" } else { "Nacht" }, "ohne Beleg", r.night, cx))
    }

    pub fn render_rates(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let (one, year) = (self.is_narrow(window), self.rates_year());
        let editor = self.rates.open.clone().map(|o| self.rate_editor(&o, one, window, cx));
        if one && let Some(e) = editor {
            return div().flex().flex_1().min_h_0().w_full().child(e.flex_1());
        }
        let width = self.width(window) - if editor.is_some() { f32::from(EDITOR) } else { 0. } - 2. * EDGE;
        let c = Columns::of(width);
        let query = self.rates.search.read(cx).value().to_string();
        let mut rates = shown(&self.state.rates, year, &query);
        // the latest of them, above the table as long as nothing is looked for
        let at_home = rates.iter().filter(|r| r.place.is_empty()).max_by_key(|r| r.from).copied().filter(|_| query.trim().is_empty());
        if let Some(h) = at_home {
            rates.retain(|r| !std::ptr::eq(*r, h));
        }
        let twice: Vec<bool> = rates.iter().map(|r| rates.iter().filter(|o| o.place == r.place).count() > 1).collect();
        let n = rates.len();
        let rows: Vec<_> = rates.iter().enumerate().map(|(i, r)| self.rate_row(r, twice[i], i, i + 1 == n, c, cx)).collect();
        let searching = self.rates.search.read(cx).focus_handle(cx).is_focused(window);
        let years = button("rates-year", Kind::Plain, cx).relative().child(self.anchor("rates-year")).child(icon("calendar-blank").size(px(15.)).text_color(t.muted)).child(div().digits().child(year.to_string())).child(icon("caret-down").size(px(12.)).text_color(t.muted)).on_click(cx.listener(move |this, _, w, cx| {
            let mut all: Vec<i32> = this.state.rates.iter().map(|r| r.from.year()).chain([this.clock.year()]).collect();
            all.sort_unstable_by(|a, b| b.cmp(a));
            all.dedup();
            let c = all.into_iter().map(|y| crate::popup::Choice::new(y.to_string(), y.to_string())).collect();
            this.choose("rates-year", c, &year.to_string(), false, |this, v, _, cx| {
                this.rates.year = v.parse().ok();
                cx.notify();
            }, w, cx)
        }));
        let head = self.page_head("Spesensätze", "", cx).child(years).child(button("new-rate", Kind::Plain, cx).child(icon("plus").size(px(14.))).child(if one { "Ort" } else { "Neuer Ort" }).on_click(cx.listener(|this, _, w, cx| this.open_rate(Open::New, w, cx))));
        let search = box_shell("rates-search", searching, cx).h(px(CONTROL)).px(px(9.)).map(|d| if one { d.flex_1() } else { d.w(px(280.)) }).child(icon("magnifying-glass").size(px(14.)).text_color(t.muted)).child(div().flex_1().min_w_0().child(input(&self.rates.search).appearance(false).px_0().body().aria_label("Ort suchen")));
        let bar = div().flex().flex_shrink_0().items_center().gap(px(12.)).child(div().flex_1().min_w_0().when(at_home.is_some() && !one, |d| d.child(div().title().child("Ausland")))).child(search);
        let names = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(16.))
            .h(px(38.))
            .px(px(INSET))
            .border_b_1()
            .border_color(t.line)
            .rounded_t(px(PANEL - 1.))
            .bg(t.head)
            .text_color(t.muted)
            .child(div().flex_1().min_w_0().child(meta("Ort")))
            .when(c.code, |d| d.child(cell(CODE, false).child(meta("Kürzel"))))
            .when(c.from, |d| d.child(cell(FROM, false).child(meta("Gilt ab"))))
            .child(cell(c.sum, true).child(meta("24 Std.")))
            .child(cell(c.sum, true).child(meta(if c.sum < SUM { "8 Std." } else { "Über 8 Std." })))
            .child(cell(c.sum, true).child(meta("Nacht")))
            .when(c.code, |d| d.child(div().w(px(12.)).flex_shrink_0()));
        let none = rows.is_empty().then(|| div().px(px(INSET)).py(px(14.)).text_color(t.muted).child("Nichts gefunden."));
        let full = (n.max(1) as f32) * 46. + 40.;
        let table = div().flex().flex_col().flex_1().min_h_0().max_h(px(full)).rounded(px(PANEL)).border_1().border_color(t.line).bg(t.card).child(names).child(div().id("rates").flex_1().min_h_0().overflow_y_scroll().children(rows).children(none));
        let list = div().flex().flex_col().flex_1().min_w_0().h_full().child(head).child(
            div().flex().flex_col().flex_1().min_h_0().gap(px(14.)).px(px(EDGE)).pb(px(EDGE)).children(at_home.map(|r| {
                let card = self.home_rate(r, width >= 620., cx);
                div().flex().flex_col().flex_shrink_0().gap(px(12.)).pb(px(10.)).child(div().title().child(r.name.clone())).child(card)
            })).child(bar).child(table),
        );
        let side = editor.map(|e| {
            let e = div().h_full().w(EDITOR).flex_shrink_0().border_l_1().border_color(t.line).child(e);
            div().flex().h_full().flex_shrink_0().overflow_hidden().child(e).with_animation("rate-in", Animation::new(std::time::Duration::from_millis(220)).with_easing(glide), |d, x| d.w(EDITOR * x))
        });
        div().flex().flex_1().min_h_0().w_full().child(list).children(side)
    }

    fn rate_editor(&self, open: &Open, one: bool, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let p = &self.rates;
        let field = |id: &'static str, label: &'static str, i: &Entity<InputState>, cx: &App| {
            let on = i.read(cx).focus_handle(cx).is_focused(window);
            labelled(label, field_shell(id, on, false, cx).child(div().flex_1().min_w_0().digits().child(input(i).appearance(false).px_0().body().aria_label(label))), cx)
        };
        let fixed = |label, text: String, cx: &App| labelled(label, div().flex().items_center().h(px(CONTROL)).px(px(8.)).child(text), cx);
        let from = p.from;
        let starts = if matches!(open, Open::Known(..)) {
            fixed("Gilt ab", format::date(from), cx)
        } else {
            let open = move |this: &mut Self, w: &mut Window, cx: &mut Context<Self>| {
                this.pick_date("rate-from", Some(from), |this, d, _, cx| {
                    this.rates.from = d;
                    cx.notify();
                }, w, cx)
            };
            labelled("Gilt ab", self.select_field("rate-from", "Gilt ab", format::date(from), true, open, cx), cx)
        };
        let until = p.until;
        let pick = move |this: &mut Self, w: &mut Window, cx: &mut Context<Self>| {
            this.pick_date("rate-until", until.or(Some(from)), |this, d, _, cx| {
                this.rates.until = Some(d);
                cx.notify();
            }, w, cx)
        };
        let ends = div().flex().items_center().gap(px(4.)).child(div().flex_1().min_w_0().child(self.select_field("rate-until", "Gilt bis", until.map_or("Auf Weiteres".into(), format::date), true, pick, cx))).when(until.is_some(), |d| {
            d.child(icon_button("rate-open-end", "x", "Auf Weiteres", cx).on_click(cx.listener(|this, _, _, cx| {
                this.rates.until = None;
                cx.notify();
            })))
        });
        let title = if *open == Open::New { "Neuer Ort".to_string() } else { self.rate(match open { Open::Known(p, _) | Open::Next(p) => p, Open::New => "" }, None).map(|r| r.name.clone()).unwrap_or_default() };
        let bar = div().flex().h(px(BAR)).flex_shrink_0().items_center().gap(px(8.)).pl(px(EDGE)).pr(px(14.)).border_b_1().border_color(t.line).child(div().flex_1().min_w_0().truncate().title().child(title)).child(icon_button("rate-close", "x", "Schließen (Esc)", cx).on_click(cx.listener(|this, _, w, cx| {
            this.close_rate(w, cx);
        })));
        let save = disabled(button("rate-save", Kind::Primary, cx).child(if p.saving { "Speichert …" } else { "Speichern" }), p.saving).on_click(cx.listener(|this, _, w, cx| this.save_rate(w, cx)));
        let mut buttons = div().flex().flex_wrap().gap(px(8.)).child(save);
        if let Open::Known(place, from) = open {
            let (next, gone, from, name) = (place.clone(), place.clone(), *from, self.rate(place, Some(*from)).map(|r| r.name.clone()).unwrap_or_default());
            buttons = buttons
                .child(button("rate-next", Kind::Plain, cx).child("Neuer Satz").tip("Für denselben Ort ab einem späteren Tag").on_click(cx.listener(move |this, _, w, cx| this.open_rate(Open::Next(next.clone()), w, cx))))
                .child(button("rate-remove", Kind::Quiet, cx).child("Löschen").on_click(cx.listener(move |this, _, w, cx| {
                    let place = gone.clone();
                    this.confirm(format!("Satz für {name} ab {} löschen?", format::date(from)), "Reisen in dieser Zeit werden dann ohne ihn berechnet.", "Löschen", move |this, w, cx| this.send_rate(Admin::RemoveRate { place: place.clone(), from }, "Gelöscht", w, cx), w, cx)
                })));
        }
        let fields = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(field("rate-name", "Ort", &p.name, cx))
            .when(*open == Open::New, |d| d.child(field("rate-place", "Kürzel", &p.place, cx)))
            .child(field("rate-full", "24 Stunden, €", &p.sums[0], cx))
            .child(field("rate-part", "Über 8 Std., €", &p.sums[1], cx))
            .child(field("rate-night", "Übernachtung, €", &p.sums[2], cx))
            .child(starts)
            .child(labelled("Gilt bis", ends, cx));
        let body = div().id("rate-editor").flex_1().min_h_0().overflow_y_scroll().child(div().flex().flex_col().gap(px(16.)).px(px(EDGE)).py(px(14.)).when(one, |d| d.max_w(px(560.))).child(fields).children(p.problem.clone().map(|e| div().text_color(t.danger).child(e))).child(buttons));
        div().flex().flex_col().min_w_0().h_full().child(bar).child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn a_year_shows_what_applies_in_it() {
        let d = |y| NaiveDate::from_ymd_opt(y, 1, 1).unwrap();
        let r = |place: &str, name: &str, from: i32, until: Option<i32>| Rate { place: place.into(), name: name.into(), from: d(from), until: until.and_then(|y| NaiveDate::from_ymd_opt(y, 12, 31)), ..Default::default() };
        let all = [r("FR", "Frankreich", 2026, Some(2026)), r("FR", "Frankreich", 2027, None), r("AT", "Österreich", 2027, None), r("", "Deutschland", 2020, None)];
        let names = |y, q: &str| shown(&all, y, q).iter().map(|r| format!("{} {}", r.name, r.from.year())).collect::<Vec<_>>();
        assert_eq!(names(2027, ""), ["Deutschland 2020", "Frankreich 2027", "Österreich 2027"]);
        assert_eq!(names(2026, ""), ["Deutschland 2020", "Frankreich 2026"]);
        assert_eq!(names(2027, " öster"), ["Österreich 2027"]);
    }
}
