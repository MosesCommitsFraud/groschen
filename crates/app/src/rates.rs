//! For admins: what is paid per day and night of a trip, by place. The table comes with the server; what is changed here
//! applies to everybody.

use crate::desk::Desk;
use crate::theme::{BAR, CONTROL, EDGE, Look as _, Type as _};
use crate::trips::labelled;
use crate::ui::*;
use chrono::{Datelike, NaiveDate};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_client::link::proto::Admin;
use groschen_model::{Rate, format};

const COLUMN: Pixels = px(76.);
const EDITOR: Pixels = px(400.);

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

    fn rate_row(&self, r: &Rate, twice: bool, i: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = cx.look().clone();
        let me = Open::Known(r.place.clone(), r.from);
        let on = self.rates.open.as_ref() == Some(&me);
        let sum = |v| div().w(COLUMN).flex_shrink_0().text_right().digits().child(format::amount(v, "EUR"));
        div()
            .id(("rate", i))
            .flex()
            .items_center()
            .h(px(36.))
            .px(px(EDGE - 16.))
            .mx(px(16.))
            .rounded(px(6.))
            .cursor_pointer()
            .tab_index(0)
            .focus_visible(|s| s.bg(t.hover))
            .map(|d| if on { d.bg(t.selected) } else { d.hover(|s| s.bg(t.hover)) })
            .child(div().flex_1().min_w_0().truncate().child(if twice { format!("{}, ab {}", r.name, format::date(r.from)) } else { r.name.clone() }))
            .children([r.full, r.part, r.night].map(sum))
            .on_click(cx.listener(move |this, _, w, cx| this.open_rate(me.clone(), w, cx)))
    }

    pub fn render_rates(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let (one, year) = (self.is_narrow(window), self.rates_year());
        let editor = self.rates.open.clone().map(|o| self.rate_editor(&o, one, window, cx));
        if one && let Some(e) = editor {
            return div().flex().flex_1().min_h_0().w_full().child(e.flex_1());
        }
        let rates = shown(&self.state.rates, year, &self.rates.search.read(cx).value());
        let twice: Vec<bool> = rates.iter().map(|r| rates.iter().filter(|o| o.place == r.place).count() > 1).collect();
        let rows: Vec<_> = rates.iter().enumerate().map(|(i, r)| self.rate_row(r, twice[i], i, cx)).collect();
        let searching = self.rates.search.read(cx).focus_handle(cx).is_focused(window);
        let years = button("rates-year", Kind::Plain, cx).relative().child(self.anchor("rates-year")).child(year.to_string()).child(icon("caret-down").size(px(14.))).on_click(cx.listener(move |this, _, w, cx| {
            let mut all: Vec<i32> = this.state.rates.iter().map(|r| r.from.year()).chain([this.clock.year()]).collect();
            all.sort_unstable_by(|a, b| b.cmp(a));
            all.dedup();
            let c = all.into_iter().map(|y| crate::popup::Choice::new(y.to_string(), y.to_string())).collect();
            this.choose("rates-year", c, &year.to_string(), false, |this, v, _, cx| {
                this.rates.year = v.parse().ok();
                cx.notify();
            }, w, cx)
        }));
        let head = self.page_head("Spesensätze", "", cx).child(years).child(button("new-rate", Kind::Plain, cx).child(icon("plus").size(px(14.))).child("Ort").tip("Einen Ort hinzufügen").on_click(cx.listener(|this, _, w, cx| this.open_rate(Open::New, w, cx))));
        let search = div().px(px(EDGE)).pb(px(10.)).child(box_shell("rates-search", searching, cx).h(px(CONTROL)).px(px(9.)).child(icon("magnifying-glass").size(px(14.)).text_color(t.muted)).child(div().flex_1().min_w_0().child(input(&self.rates.search).appearance(false).px_0().body().aria_label("Ort suchen"))));
        let column = |label: &'static str| div().w(COLUMN).flex_shrink_0().text_right().child(label);
        let names = div().flex().items_center().h(px(28.)).px(px(EDGE)).small().text_color(t.muted).border_b_1().border_color(t.line).child(div().flex_1().child("Ort")).child(column("24 Std.")).child(column("Über 8 Std.")).child(column("Nacht"));
        let none = rows.is_empty().then(|| div().px(px(EDGE)).py(px(12.)).text_color(t.muted).child("Nichts gefunden."));
        let list = div().flex().flex_col().flex_1().min_w_0().h_full().child(head).child(search).child(names).child(div().id("rates").flex_1().min_h_0().overflow_y_scroll().py(px(6.)).children(rows).children(none));
        div().flex().flex_1().min_h_0().w_full().child(list).children(editor.map(|e| e.w(EDITOR).flex_shrink_0().border_l_1().border_color(t.line)))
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
