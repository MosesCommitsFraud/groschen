//! The values of the open receipt, changed where they stand.

use crate::compose::Purpose;
use crate::desk::Desk;
use crate::popup::Choice;
use crate::theme::{BAR, CONTROL, EDGE, Look as _, Type as _, alpha};
use crate::ui::*;
use chrono::{Datelike, NaiveDate};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_client::link::proto::LogEntry;
use groschen_model::{Action, Change, Field, HintKind, Paid, Payment, Receipt, Status, Tax, format};
use std::collections::BTreeMap;

pub const LABEL: f32 = 124.;
/// What stands where a value can be entered and none is there.
pub const EMPTY: &str = "Leer";
/// Of a value in a card, its own text set in by what a field keeps from its edge.
const ROW: f32 = 38.;

pub struct TaxRow {
    pub rate: u32,
    pub net: Entity<InputState>,
    pub tax: Entity<InputState>,
}

pub struct Form {
    /// The receipt the fields belong to.
    pub receipt: String,
    pub inputs: BTreeMap<Field, Entity<InputState>>,
    /// What stood in them when they were filled: only what differs was typed by the person.
    shown: BTreeMap<Field, String>,
    /// For everything that is chosen instead of typed.
    handles: BTreeMap<Field, FocusHandle>,
    pub taxes: Vec<TaxRow>,
    taxes_shown: Vec<Tax>,
    /// What was typed cannot be used.
    pub wrong: Option<(Field, &'static str)>,
    pub answer: Entity<InputState>,
    pub log: Option<Vec<LogEntry>>,
    pub log_open: bool,
    _subs: Vec<Subscription>,
    _tax_subs: Vec<Subscription>,
}

const TYPED: [Field; 9] = [Field::What, Field::Merchant, Field::Date, Field::Gross, Field::Euro, Field::Tip, Field::Occasion, Field::Guests, Field::Number];
const CHOSEN: [Field; 7] = [Field::Currency, Field::Category, Field::Trip, Field::Project, Field::CostCenter, Field::Payment, Field::Person];

/// "13.1.", "13.01.27", "130127", "13.1.2027", "2027-01-13", "heute", "gestern". Without a year: the last one it can be.
pub fn parse_date(text: &str, today: NaiveDate) -> Option<NaiveDate> {
    let t = text.trim().to_lowercase();
    match t.as_str() {
        "heute" => return Some(today),
        "gestern" => return today.pred_opt(),
        "vorgestern" => return today.pred_opt()?.pred_opt(),
        _ => {}
    }
    if let Ok(d) = t.parse::<NaiveDate>() {
        return Some(d);
    }
    let digits = t.chars().all(|c| c.is_ascii_digit());
    let parts: Vec<&str> = if digits && matches!(t.len(), 4 | 6 | 8) { vec![&t[..2], &t[2..4], &t[4..]] } else { t.split(['.', '-', '/', ' ']).filter(|p| !p.is_empty()).collect() };
    let number = |i: usize| parts.get(i).filter(|p| !p.is_empty()).map(|p| p.parse::<u32>());
    let (day, month) = (number(0)?.ok()?, number(1)?.ok()?);
    if parts.len() > 3 {
        return None;
    }
    match number(2) {
        Some(y) => {
            let y = y.ok()?;
            NaiveDate::from_ymd_opt(if y < 100 { 2000 + y as i32 } else { y as i32 }, month, day).filter(|d| d.year() >= 1990)
        }
        None => {
            let d = NaiveDate::from_ymd_opt(today.year(), month, day)?;
            // receipts are from the past
            if d > today + chrono::Days::new(31) { NaiveDate::from_ymd_opt(today.year() - 1, month, day) } else { Some(d) }
        }
    }
}

/// How a value stands in its text field.
fn written(r: &Receipt, field: Field) -> String {
    let money = |v: Option<i64>, c: &str| v.map(|v| format::amount(v, c)).unwrap_or_default();
    match r.get(field) {
        Change::What(s) | Change::Merchant(s) | Change::Occasion(s) | Change::Guests(s) | Change::Number(s) => s,
        Change::Date(d) => d.map(format::date).unwrap_or_default(),
        Change::Gross(v) | Change::Tip(v) => money(v, r.currency()),
        Change::Euro(v) => money(v, "EUR"),
        _ => String::new(),
    }
}

/// What was typed, as a change; or why it cannot be one.
fn read(field: Field, text: &str, currency: &str, today: NaiveDate) -> Result<Change, &'static str> {
    let text = text.trim();
    let money = |c: &str| if text.is_empty() { Ok(None) } else { format::parse_amount(text, c).map(Some).ok_or("Das ist kein Betrag.") };
    Ok(match field {
        Field::What => Change::What(text.into()),
        Field::Merchant => Change::Merchant(text.into()),
        Field::Occasion => Change::Occasion(text.into()),
        Field::Guests => Change::Guests(text.into()),
        Field::Number => Change::Number(text.into()),
        Field::Gross => Change::Gross(money(currency)?),
        Field::Tip => Change::Tip(money(currency)?),
        Field::Euro => Change::Euro(money("EUR")?),
        Field::Date if text.is_empty() => Change::Date(None),
        Field::Date => Change::Date(Some(parse_date(text, today).ok_or("Das ist kein Datum.")?)),
        _ => return Err("Das lässt sich nicht eintippen."),
    })
}

impl Form {
    pub fn new(window: &mut Window, cx: &mut Context<Desk>) -> Self {
        let mut subs = vec![];
        let mut inputs = BTreeMap::new();
        for f in TYPED {
            let i = cx.new(|cx| InputState::new(window, cx).placeholder(EMPTY));
            subs.push(cx.subscribe_in(&i, window, move |this, _, e: &InputEvent, window, cx| match e {
                InputEvent::Blur => this.take_field(f, window, cx),
                InputEvent::PressEnter { secondary: false, .. } => {
                    this.take_field(f, window, cx);
                    window.focus_next(cx);
                }
                InputEvent::Change if this.form.wrong.is_some_and(|w| w.0 == f) => {
                    this.form.wrong = None;
                    cx.notify();
                }
                InputEvent::Focus => cx.notify(),
                _ => {}
            }));
            inputs.insert(f, i);
        }
        inputs[&Field::Gross].update(cx, |i, cx| i.set_placeholder("Betrag", window, cx));
        let answer = cx.new(|cx| InputState::new(window, cx).placeholder("Antwort"));
        subs.push(cx.subscribe_in(&answer, window, |this, _, e: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = e {
                this.send_answer(window, cx);
            }
        }));
        let handles = CHOSEN.into_iter().map(|f| (f, cx.focus_handle().tab_stop(true))).collect();
        Self { receipt: String::new(), inputs, shown: BTreeMap::new(), handles, taxes: vec![], taxes_shown: vec![], wrong: None, answer, log: None, log_open: false, _subs: subs, _tax_subs: vec![] }
    }

    /// Whether one of the text fields has the keyboard.
    pub fn typing(&self, window: &Window, cx: &App) -> bool {
        let taxes = self.taxes.iter().flat_map(|t| [&t.net, &t.tax]);
        self.inputs.values().chain(taxes).chain([&self.answer]).any(|i| i.read(cx).focus_handle(cx).is_focused(window))
    }
}

impl Desk {
    pub fn may_edit(&self, r: &Receipt) -> bool {
        match r.status {
            Status::Refunded | Status::Rejected => false,
            Status::Checked => self.state.me.admin,
            _ => true,
        }
    }

    /// Brings the fields up to date with the open receipt. What is being typed stays.
    pub fn fill_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.open_receipt().cloned() else {
            self.form.receipt.clear();
            return;
        };
        let other = self.form.receipt != r.id;
        if other {
            self.form.receipt = r.id.clone();
            (self.form.wrong, self.form.log, self.form.log_open) = (None, None, false);
            self.form.answer.update(cx, |i, cx| i.set_value("", window, cx));
        }
        for f in TYPED {
            let text = written(&r, f);
            let i = self.form.inputs[&f].clone();
            let busy = !other && i.read(cx).focus_handle(cx).is_focused(window) && i.read(cx).value() != *self.form.shown.get(&f).map_or("", |s| s);
            if !busy && !self.form.wrong.is_some_and(|w| w.0 == f) {
                if i.read(cx).value() != text {
                    i.update(cx, |i, cx| i.set_value(text.clone(), window, cx));
                }
                self.form.shown.insert(f, text);
            }
        }
        if other || self.form.taxes_shown != r.fields.taxes {
            self.fill_taxes(&r, window, cx);
        }
    }

    fn fill_taxes(&mut self, r: &Receipt, window: &mut Window, cx: &mut Context<Self>) {
        self.form.taxes_shown = r.fields.taxes.clone();
        self.form._tax_subs.clear();
        let mut rows = vec![];
        for t in &r.fields.taxes {
            let mut field = |v: i64| {
                let i = cx.new(|cx| InputState::new(window, cx).default_value(format::amount(v, r.currency())));
                self.form._tax_subs.push(cx.subscribe_in(&i, window, |this, _, e: &InputEvent, window, cx| match e {
                    InputEvent::Blur => this.take_taxes(window, cx),
                    InputEvent::PressEnter { secondary: false, .. } => {
                        this.take_taxes(window, cx);
                        window.focus_next(cx);
                    }
                    InputEvent::Focus => cx.notify(),
                    _ => {}
                }));
                i
            };
            rows.push(TaxRow { rate: t.rate, net: field(t.net), tax: field(t.tax) });
        }
        self.form.taxes = rows;
    }

    pub fn change(&mut self, change: Change, cx: &mut Context<Self>) {
        let receipt = self.form.receipt.clone();
        self.act(Action::Edit { receipt, changes: vec![change] }, cx);
    }

    /// Takes over what was typed into a field.
    fn take_field(&mut self, f: Field, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let Some(r) = self.state.receipt(&self.form.receipt).cloned() else { return };
        let text = self.form.inputs[&f].read(cx).value().to_string();
        if self.form.shown.get(&f).is_some_and(|s| *s == text) || !self.may_edit(&r) {
            return;
        }
        match read(f, &text, r.currency(), self.today()) {
            Ok(c) => {
                self.form.wrong = None;
                self.form.shown.insert(f, text);
                if c != r.get(f) {
                    self.change(c, cx);
                }
                self.fill_form(window, cx);
            }
            Err(why) => self.form.wrong = Some((f, why)),
        }
    }

    fn take_taxes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let Some(r) = self.state.receipt(&self.form.receipt).cloned() else { return };
        let mut taxes = vec![];
        for t in &self.form.taxes {
            let get = |i: &Entity<InputState>| format::parse_amount(&i.read(cx).value(), r.currency());
            let (Some(net), Some(tax)) = (get(&t.net), get(&t.tax)) else {
                self.form.wrong = Some((Field::Taxes, "Das ist kein Betrag."));
                return;
            };
            taxes.push(Tax { rate: t.rate, net, tax });
        }
        self.form.wrong = self.form.wrong.filter(|w| w.0 != Field::Taxes);
        if taxes != r.fields.taxes && self.may_edit(&r) {
            self.change(Change::Taxes(taxes), cx);
            self.fill_form(window, cx);
        }
    }

    /// Before another receipt is opened or the window closes.
    pub fn take_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.receipt.is_empty() {
            return;
        }
        for f in TYPED {
            self.take_field(f, window, cx);
        }
        self.take_taxes(window, cx);
    }

    /// Puts back what stood there before. False when nothing was typed.
    pub fn undo_typing(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(f) = TYPED.into_iter().find(|f| self.form.inputs[f].read(cx).focus_handle(cx).is_focused(window)) else { return false };
        let old = self.form.shown.get(&f).cloned().unwrap_or_default();
        let i = self.form.inputs[&f].clone();
        self.form.wrong = None;
        if i.read(cx).value() == old {
            return false;
        }
        i.update(cx, |i, cx| i.set_value(old, window, cx));
        cx.notify();
        true
    }

    pub fn send_answer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.form.answer.read(cx).value().trim().to_string();
        if !text.is_empty() {
            let receipt = self.form.receipt.clone();
            self.act(Action::Answer { receipt, text }, cx);
            self.form.answer.update(cx, |i, cx| i.set_value("", window, cx));
        }
    }

    /// What can be chosen for a field, and what is chosen now.
    fn choices(&self, r: &Receipt, field: Field) -> (Vec<Choice>, String) {
        let l = &self.state.lists;
        let f = &r.fields;
        let none = |mut v: Vec<Choice>, now: &str, text: &str| {
            if !now.is_empty() {
                v.push(Choice::new("", text).icon("x").line());
            }
            v
        };
        match field {
            Field::Category => (none(l.categories.iter().filter(|c| !c.retired || c.id == f.category).map(|c| Choice::new(&c.id, &c.name)).collect(), &f.category, "Keine Kategorie"), f.category.clone()),
            Field::CostCenter => (none(l.cost_centers.iter().filter(|c| !c.retired || c.id == f.cost_center).map(|c| Choice::new(&c.id, c.label())).collect(), &f.cost_center, "Keine Kostenstelle"), f.cost_center.clone()),
            Field::Trip => {
                let mut trips: Vec<_> = self.state.trips.iter().filter(|t| t.person == r.person).collect();
                trips.sort_by_key(|t| std::cmp::Reverse(t.start));
                (none(trips.iter().map(|t| Choice::new(&t.id, &t.title).detail(format::date(t.start.date()))).collect(), &f.trip, "Keine Reise"), f.trip.clone())
            }
            Field::Project => {
                let mut names: Vec<String> = l.projects.iter().filter(|p| !p.retired).map(|p| p.name.clone()).chain(self.state.receipts.iter().map(|r| r.fields.project.clone())).filter(|p| !p.is_empty()).collect();
                names.sort_by_key(|n| n.to_lowercase());
                names.dedup();
                (none(names.iter().map(|n| Choice::new(n, n)).collect(), &f.project, "Kein Projekt"), f.project.clone())
            }
            Field::Payment => (Payment::ALL.iter().enumerate().skip(1).map(|(i, p)| Choice::new(i.to_string(), p.label())).collect(), Payment::ALL.iter().position(|p| *p == f.payment).unwrap_or(0).to_string()),
            Field::Currency => {
                const KNOWN: [(&str, &str); 12] = [("EUR", "Euro"), ("CHF", "Schweizer Franken"), ("USD", "US-Dollar"), ("GBP", "Britisches Pfund"), ("PLN", "Złoty"), ("CZK", "Tschechische Krone"), ("DKK", "Dänische Krone"), ("SEK", "Schwedische Krone"), ("NOK", "Norwegische Krone"), ("HUF", "Forint"), ("TRY", "Türkische Lira"), ("JPY", "Yen")];
                (KNOWN.map(|(c, n)| Choice::new(c, c).detail(n)).into(), r.currency().into())
            }
            Field::Person => (self.state.people.iter().map(|p| Choice::new(&p.id, &p.name)).collect(), r.person.clone()),
            _ => (vec![], String::new()),
        }
    }

    /// What stands in a field that is chosen.
    fn chosen(&self, r: &Receipt, field: Field) -> String {
        let f = &r.fields;
        match field {
            Field::Category => self.state.lists.category(&f.category).unwrap_or(&f.category).into(),
            Field::CostCenter => self.state.lists.cost_center(&f.cost_center).unwrap_or_else(|| f.cost_center.clone()),
            Field::Trip => self.state.trip(&f.trip).map(|t| t.title.clone()).unwrap_or_default(),
            Field::Project => f.project.clone(),
            Field::Payment => if f.payment == Payment::Unknown { String::new() } else { f.payment.label().into() },
            Field::Currency => r.currency().into(),
            Field::Person => self.state.person_name(&r.person).into(),
            _ => String::new(),
        }
    }

    pub fn open_choice(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.open_receipt().cloned().filter(|r| self.may_edit(r)) else { return };
        let (choices, now) = self.choices(&r, field);
        let free = matches!(field, Field::Project | Field::Currency);
        self.choose(
            format!("field-{field:?}"),
            choices,
            &now,
            free,
            move |this, v, _, cx| {
                let v = v.to_string();
                let change = match field {
                    Field::Category => Change::Category(v),
                    Field::CostCenter => Change::CostCenter(v),
                    Field::Trip => Change::Trip(v),
                    Field::Project => Change::Project(v),
                    Field::Currency => Change::Currency(v),
                    Field::Person => Change::Person(v),
                    Field::Payment => Change::Payment(v.parse::<usize>().ok().and_then(|i| Payment::ALL.get(i).copied()).unwrap_or_default()),
                    _ => return,
                };
                this.change(change, cx);
            },
            window,
            cx,
        );
    }

    // ---- drawing

    fn row(&self, r: &Receipt, field: Field, control: impl IntoElement, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let doubt = r.marks.get(&field).map(|m| m.doubt.clone()).filter(|d| !d.is_empty());
        let wrong = self.form.wrong.filter(|w| w.0 == field).map(|w| w.1);
        // missing though it is needed: the row says so, the reason stands above
        let missing = field == Field::Guests && r.get(field).is_empty() && r.hints.iter().any(|h| h.kind == HintKind::Missing);
        div()
            .flex()
            .min_h(px(ROW))
            .py(px(3.))
            .pr(px(6.))
            .when(missing || doubt.is_some(), |d| d.bg(t.warn_soft))
            .child(div().w(px(LABEL)).pl(px(14.)).flex_shrink_0().h(px(CONTROL)).flex().items_center().text_color(t.muted).child(field.label()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(control)
                    .when_some(wrong, |d, w| d.child(div().pt(px(1.)).pb(px(5.)).pl(px(8.)).small().text_color(t.danger).child(w)))
                    .when_some(doubt.filter(|_| wrong.is_none()), |d, why| {
                        let same = r.get(field);
                        d.child(
                            div().flex().items_center().gap(px(8.)).pt(px(1.)).pb(px(5.)).pl(px(8.)).small().text_color(t.warn).child(div().flex_1().min_w_0().child(why)).when(self.may_edit(r), |d| {
                                d.child(div().id(SharedString::from(format!("right-{field:?}"))).pl(px(4.)).pr(px(10.)).strong().cursor_pointer().tab_index(0).rounded(px(3.)).focus_visible(|s| s.bg(t.warn_soft)).hover(|s| s.underline()).child("Stimmt").role(Role::Button).on_click(cx.listener(move |this, _, _, cx| this.change(same.clone(), cx))))
                            }),
                        )
                    }),
            )
    }

    /// A value that is typed, or plain text where it can no longer be changed.
    fn typed(&self, r: &Receipt, field: Field, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        if !self.may_edit(r) {
            return plain(written(r, field)).into_any_element();
        }
        let i = &self.form.inputs[&field];
        let focused = i.read(cx).focus_handle(cx).is_focused(window);
        let shell = field_shell(SharedString::from(format!("field-{field:?}")), focused, false, cx);
        let date = field == Field::Date;
        let amount = matches!(field, Field::Tip | Field::Euro);
        let input = div().flex_1().min_w_0().digits().child(input(i).appearance(false).px_0().body().when(amount, |i| i.text_right()).aria_label(field.label()));
        shell
            .relative()
            .child(self.anchor(format!("field-{field:?}")))
            .child(input)
            .when(date, |d| {
                let now = r.fields.date;
                d.child(div().id("open-calendar").role(Role::Button).aria_label("Kalender").occlude().cursor_pointer().text_color(cx.look().muted).child(icon("calendar-blank")).on_click(cx.listener(move |this, _, w, cx| {
                    this.pick_date("field-Date", now, |this, day, w, cx| {
                        this.change(Change::Date(Some(day)), cx);
                        this.fill_form(w, cx);
                    }, w, cx)
                })))
            })
            .into_any_element()
    }

    /// A value that is chosen from a list.
    fn picker(&self, r: &Receipt, field: Field, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let text = self.chosen(r, field);
        if !self.may_edit(r) {
            return plain(text).into_any_element();
        }
        let t = cx.look().clone();
        let handle = &self.form.handles[&field];
        let key = format!("field-{field:?}");
        let open = self.popup.as_ref().is_some_and(|p| p.key == key);
        let on = handle.is_focused(window) || open;
        field_shell(SharedString::from(key.clone()), on, false, cx)
            .relative()
            .when(field == Field::Currency, |d| d.h(px(40.)))
            .track_focus(handle)
            .role(Role::ComboBox)
            .aria_value(text.clone())
            .cursor_pointer()
            .aria_label(field.label())
            .child(self.anchor(key))
            .child(div().flex_1().min_w_0().truncate().map(|d| if text.is_empty() { d.text_color(t.muted).child(EMPTY) } else { d.child(text) }))
            .child(div().text_color(t.muted).child(icon("caret-down").size(px(14.))))
            .on_click(cx.listener(move |this, _, w, cx| this.open_choice(field, w, cx)))
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, w, cx| {
                if matches!(e.keystroke.key.as_str(), "down" | "space") && !e.keystroke.modifiers.modified() {
                    this.open_choice(field, w, cx);
                    cx.stop_propagation();
                }
            }))
            .into_any_element()
    }

    fn amount(&self, r: &Receipt, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let wrong = self.form.wrong.filter(|w| w.0 == Field::Gross).map(|w| w.1);
        let doubt = r.marks.get(&Field::Gross).map(|m| m.doubt.clone()).filter(|d| !d.is_empty());
        if !self.may_edit(r) {
            return div().figure().digits().child(r.fields.gross.map(|g| format::money(g, r.currency())).unwrap_or("Ohne Betrag".into()));
        }
        let i = &self.form.inputs[&Field::Gross];
        let focused = i.read(cx).focus_handle(cx).is_focused(window);
        let same = r.get(Field::Gross);
        div()
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(
                div()
                    .flex()
                    .ml(px(-8.))
                    .gap(px(2.))
                    .child(field_shell("field-Gross", focused, doubt.is_some(), cx).w(px(164.)).h(px(40.)).child(div().flex_1().min_w_0().digits().child(input(i).appearance(false).h(px(38.)).px_0().figure().aria_label("Betrag"))))
                    .child(div().w(px(76.)).child(self.picker(r, Field::Currency, window, cx))),
            )
            .when_some(wrong, |d, w| d.child(div().small().text_color(t.danger).child(w)))
            .when_some(doubt.filter(|_| wrong.is_none()), |d, why| {
                d.child(div().flex().gap(px(8.)).small().text_color(t.warn).child(div().flex_1().child(why)).child(div().id("right-Gross").px(px(4.)).strong().cursor_pointer().tab_index(0).hover(|s| s.underline()).child("Stimmt").on_click(cx.listener(move |this, _, _, cx| this.change(same.clone(), cx)))))
            })
    }

    fn taxes(&self, r: &Receipt, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let edit = self.may_edit(r);
        let mut d = div().flex().flex_col().gap(px(4.));
        if edit && !self.form.taxes.is_empty() {
            let head = |text: &'static str| div().flex_1().px(px(8.)).text_right().child(text);
            d = d.child(div().flex().gap(px(4.)).h(px(CONTROL - 4.)).items_center().small().text_color(t.muted).child(head("Satz").w(px(70.)).flex_none().text_left()).child(head("Netto")).child(head("Steuer")));
        }
        for (i, row) in self.form.taxes.iter().enumerate() {
            let Some(tax) = r.fields.taxes.get(i) else { continue };
            if !edit {
                d = d.child(plain(format!("{}   {}", format::rate(tax.rate), format::money(tax.tax, r.currency()))).digits());
                continue;
            }
            let key = format!("tax-{i}");
            let input = |id: &str, state: &Entity<InputState>, label: &'static str| {
                let on = state.read(cx).focus_handle(cx).is_focused(window);
                field_shell(SharedString::from(format!("{id}-{i}")), on, false, cx).flex_1().child(div().flex_1().min_w_0().digits().child(input(state).appearance(false).px_0().body().text_right().aria_label(label)))
            };
            let (net, amount) = (input("net", &row.net, "Netto"), input("tax", &row.tax, "Steuer"));
            d = d.child(
                div()
                    .flex()
                    .gap(px(4.))
                    .child(
                        field_shell(SharedString::from(key.clone()), false, false, cx)
                            .relative()
                            .w(px(70.))
                            .flex_shrink_0()
                            .cursor_pointer()
                            .tab_index(0)
                            .focus_visible(|s| s.border_color(t.accent))
                            .child(self.anchor(key.clone()))
                            .child(div().flex_1().digits().child(format::rate(tax.rate)))
                            .on_click(cx.listener(move |this, _, w, cx| this.choose_rate(i, w, cx))),
                    )
                    .child(net)
                    .child(amount),
            );
        }
        if edit && r.fields.taxes.len() < 4 {
            let first = r.fields.taxes.is_empty();
            d = d.child(
                div().flex().child(
                    button("add-rate", Kind::Quiet, cx)
                        .relative()
                        .px(px(7.))
                        .child(self.anchor("add-rate"))
                        .child(icon("plus").size(px(14.)))
                        .child(if first { "Steuersatz" } else { "Weiterer Satz" })
                        .on_click(cx.listener(|this, _, w, cx| this.choose_rate(usize::MAX, w, cx))),
                ),
            );
        }
        d
    }

    /// `at`: which of the rates; beyond the last one a new one is added with what is left of the amount.
    fn choose_rate(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.open_receipt().cloned() else { return };
        let now = r.fields.taxes.get(at).map(|t| t.rate.to_string()).unwrap_or_default();
        let mut choices: Vec<Choice> = [1900, 700, 0].map(|v: u32| Choice::new(v.to_string(), format::rate(v))).into();
        for t in &r.fields.taxes {
            if !choices.iter().any(|c| c.value == t.rate.to_string()) {
                choices.push(Choice::new(t.rate.to_string(), format::rate(t.rate)));
            }
        }
        if at < r.fields.taxes.len() {
            choices.push(Choice::new("-", "Entfernen").icon("trash").line());
        }
        let key = if at < r.fields.taxes.len() { format!("tax-{at}") } else { "add-rate".into() };
        self.choose(
            key,
            choices,
            &now,
            false,
            move |this, v, w, cx| {
                let Some(r) = this.open_receipt().cloned() else { return };
                let mut taxes = r.fields.taxes.clone();
                match v.parse::<u32>() {
                    Ok(rate) if at < taxes.len() => taxes[at] = Tax::from_gross(rate, taxes[at].gross()),
                    Ok(rate) => {
                        let left = r.fields.gross.unwrap_or(0) - r.fields.tip.unwrap_or(0) - taxes.iter().map(Tax::gross).sum::<i64>();
                        taxes.push(Tax::from_gross(rate, left));
                    }
                    Err(_) => {
                        taxes.remove(at);
                    }
                }
                this.change(Change::Taxes(taxes), cx);
                this.fill_form(w, cx);
            },
            window,
            cx,
        );
    }

    /// What the sheet says above the receipt: what it is, where it stands, and the way to the next one.
    pub fn fields_bar(&self, r: &Receipt, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let (tone, word) = self.mark(r);
        let unsent = self.state.unsent.contains(&r.id);
        let all = self.listed();
        let at = all.iter().position(|i| *i == r.id);
        let n = all.len();
        let walk = |id: &'static str, name: &str, tip: &'static str, by: isize, off: bool, cx: &mut Context<Self>| disabled(icon_button(id, name, tip, cx), off).when(!off, |b| b.on_click(cx.listener(move |this, _, w, cx| this.step(by, false, w, cx))));
        div()
            .flex()
            .h(px(BAR))
            .flex_shrink_0()
            .pl(px(EDGE))
            .pr(px(14.))
            .gap(px(4.))
            .items_center()
            .border_b_1()
            .border_color(t.line)
            .child(div().min_w_0().truncate().title().child(r.title().to_string()))
            .child(div().pl(px(6.)).flex_shrink_0().child(badge(word, tone, cx)))
            .when(unsent, |d| d.child(div().id("unsent").pl(px(6.)).text_color(t.muted).child(icon("cloud-arrow-up")).tip("Noch nicht übertragen")))
            .child(div().flex_1())
            .when_some(at.filter(|_| n > 1), |d, i| {
                d.child(div().pr(px(4.)).flex_shrink_0().text_size(px(13.)).digits().text_color(t.muted).child(format!("{} von {n}", i + 1)))
                    .child(walk("previous", "caret-left", "Voriger Beleg (↑)", -1, i == 0, cx))
                    .child(walk("following", "caret-right", "Nächster Beleg (↓)", 1, i + 1 == n, cx))
            })
            .child(icon_button("more", "dots-three", "Mehr", cx).relative().child(self.anchor("more")).on_click(cx.listener(|this, _, w, cx| this.open_more(w, cx))))
            .child(icon_button("close", "x", "Schließen (Esc)", cx).on_click(cx.listener(|this, _, w, cx| this.open(None, w, cx))))
    }

    pub fn render_fields(&self, r: &Receipt, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let meal = r.fields.category == groschen_model::people::MEAL || !r.fields.guests.is_empty();
        let hints: Vec<_> = r.hints.iter().map(|h| {
            let (name, color) = if h.kind == HintKind::Confirmed { ("check-circle", t.accent) } else { ("warning-circle", t.warn) };
            div().flex().gap(px(8.)).text_color(if h.kind == HintKind::Confirmed { t.muted } else { t.warn }).child(div().pt(px(2.)).text_color(color).child(icon(name))).child(div().flex_1().min_w_0().child(h.text.clone()))
        }).collect();
        let failures: Vec<_> = self.state.failures.iter().filter(|f| f.target == r.id).cloned().collect();
        let typed = |f: Field, this: &Self, cx: &mut Context<Self>| {
            let c = this.typed(r, f, window, cx);
            this.row(r, f, c, cx)
        };
        let select = |f: Field, this: &Self, cx: &mut Context<Self>| {
            let c = this.picker(r, f, window, cx);
            this.row(r, f, c, cx)
        };
        let taxes = self.taxes(r, window, cx);
        let own = r.person == self.state.me.id;
        let amount = self.amount(r, window, cx);
        let mut rows = vec![typed(Field::What, self, cx), typed(Field::Merchant, self, cx), typed(Field::Date, self, cx), select(Field::Category, self, cx), typed(Field::Occasion, self, cx)];
        if meal {
            rows.push(typed(Field::Guests, self, cx));
        }
        rows.push(select(Field::Payment, self, cx));
        let details = group("Angaben", rows, cx);
        let mut rows = vec![];
        if r.is_foreign() {
            rows.push(typed(Field::Euro, self, cx));
        }
        rows.push(self.row(r, Field::Taxes, taxes, cx));
        if meal || r.fields.tip.is_some() {
            rows.push(typed(Field::Tip, self, cx));
        }
        rows.push(typed(Field::Number, self, cx));
        let money = group("Rechnung", rows, cx);
        let mut rows = vec![select(Field::Trip, self, cx), select(Field::Project, self, cx), select(Field::CostCenter, self, cx)];
        if self.state.me.admin && self.state.people.len() > 1 {
            rows.push(select(Field::Person, self, cx));
        }
        let assigned = group("Zuordnung", rows, cx);
        div()
            .flex()
            .flex_col()
            .children(failures.into_iter().map(|f| {
                div().flex().gap(px(8.)).px(px(EDGE)).py(px(10.)).border_b_1().border_color(t.line).bg(alpha(t.danger, 0.06)).text_color(t.danger).child(div().flex_1().min_w_0().child(format!("Nicht übernommen: {}", f.text))).child(div().id(SharedString::from(f.id.clone())).cursor_pointer().child(icon("x")).on_click(cx.listener(move |this, _, _, _| this.client.dismiss(&f.id))))
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .px(px(EDGE))
                    .pt(px(16.))
                    .child(amount)
                    .children(ruling(&r.reason, r.paid.as_ref(), cx))
                    .when(r.status == Status::Question || !r.question.is_empty(), |d| {
                        let waits = r.status == Status::Question;
                        d.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.))
                                .px(px(14.))
                                .pt(px(12.))
                                .pb(px(14.))
                                .rounded(px(8.))
                                .border_1()
                                .map(|d| if waits { d.bg(t.warn_soft).border_color(t.warn_line) } else { d.bg(t.card).border_color(t.line) })
                                .child(div().strong().child(r.question.clone()))
                                .when(!r.answer.is_empty(), |d| d.child(r.answer.clone()))
                                .when(waits && own, |d| {
                                    let on = self.form.answer.read(cx).focus_handle(cx).is_focused(window);
                                    d.child(
                                        div()
                                            .flex()
                                            .gap(px(8.))
                                            .child(box_shell("answer", on, cx).flex_1().child(div().flex_1().min_w_0().child(input(&self.form.answer).appearance(false).px_0().body())))
                                            .child(button("send-answer", Kind::Primary, cx).child("Antworten").on_click(cx.listener(|this, _, w, cx| this.send_answer(w, cx)))),
                                    )
                                }),
                        )
                    })
                    .when(!hints.is_empty(), |d| d.child(div().flex().flex_col().gap(px(4.)).children(hints))),
            )
            .child(details)
            .child(money)
            .child(assigned)
            .when(!r.spoken.is_empty() || (self.state.ai && self.may_edit(r)), |d| {
                let id = r.id.clone();
                let more = self.state.ai && self.may_edit(r);
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .px(px(EDGE))
                        .pt(px(20.))
                        .child(div().flex().items_center().child(div().flex_1().strong().child("Notiz")).when(more, |d| {
                            d.child(button("add-words", Kind::Quiet, cx).mr(px(-8.)).px(px(8.)).child(icon("microphone")).child("Ergänzen").on_click(cx.listener(move |this, _, w, cx| {
                                let dictate = this.state.dictation;
                                this.compose(Purpose::Add(id.clone()), dictate, w, cx)
                            })))
                        }))
                        .when(!r.spoken.is_empty(), |d| d.child(div().px(px(14.)).py(px(9.)).rounded(px(9.)).border_1().border_color(t.line).bg(t.card).child(r.spoken.clone()))),
                )
            })
            .child(self.history(cx))
    }

    fn history(&self, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let open = self.form.log_open;
        div()
            .px(px(EDGE))
            .pt(px(12.))
            .pb(px(16.))
            .child(div().flex().ml(px(-7.)).child(button("log", Kind::Quiet, cx).px(px(6.)).child(icon(if open { "caret-down" } else { "caret-right" }).size(px(12.))).child("Verlauf").on_click(cx.listener(|this, _, _, cx| this.toggle_log(cx)))))
            .when(open, |d| match &self.form.log {
                None => d.child(div().py(px(6.)).pl(px(18.)).child(spinner(16., t.muted))),
                Some(l) => d.child(div().flex().flex_col().gap(px(8.)).pt(px(4.)).pb(px(8.)).pl(px(18.)).children(l.iter().rev().map(|e| {
                    let when = chrono::DateTime::from_timestamp(e.at, 0).unwrap_or_default().with_timezone(&chrono::Local).naive_local();
                    let what = match (e.line.old.is_empty(), e.line.new.is_empty()) {
                        (true, _) => format!("{}: {}", e.line.what, e.line.new),
                        (false, true) => format!("{}: {} entfernt", e.line.what, e.line.old),
                        _ => format!("{}: {} → {}", e.line.what, e.line.old, e.line.new),
                    };
                    div().child(div().child(what)).child(div().small().text_color(t.muted).digits().child(format!("{}, {}", e.who, format::time(when))))
                }))),
            })
    }

    fn toggle_log(&mut self, cx: &mut Context<Self>) {
        self.form.log_open = !self.form.log_open;
        cx.notify();
        if !self.form.log_open {
            return;
        }
        let (client, id) = (self.client.clone(), self.form.receipt.clone());
        cx.spawn(async move |this, cx| {
            let found = client.log(&id).await;
            this.update(cx, |this, cx| {
                if this.form.receipt != id {
                    return;
                }
                match found {
                    Ok(l) => this.form.log = Some(l),
                    Err(e) => {
                        this.form.log_open = false;
                        this.say(e.to_string(), cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

pub fn group(name: &'static str, rows: Vec<Div>, cx: &App) -> Div {
    div().flex().flex_col().gap(px(8.)).px(px(EDGE)).pt(px(20.)).child(div().strong().child(name)).child(card(rows, cx))
}

/// What became of a receipt or trip: why it was rejected, or when it was paid.
pub fn ruling(reason: &str, paid: Option<&Paid>, cx: &App) -> Option<Div> {
    let t = cx.look();
    if let Some(p) = paid {
        return Some(div().flex().items_center().gap(px(8.)).text_color(t.muted).child(icon("check-circle").text_color(t.accent)).child(format!("{} am {} ausgezahlt", format::money(p.cents, "EUR"), format::date(crate::payouts::day_of(p.at)))));
    }
    (!reason.is_empty()).then(|| div().flex().flex_col().gap(px(2.)).px(px(14.)).py(px(12.)).rounded(px(8.)).border_1().border_color(alpha(t.danger, 0.3)).bg(alpha(t.danger, 0.06)).child(div().small().text_color(t.danger).child("Abgelehnt")).child(reason.to_string()))
}

/// A value that cannot be changed: without the field around it, in the same place.
pub fn plain(text: String) -> Div {
    div().min_h(px(CONTROL)).flex().items_center().px(px(8.)).min_w_0().child(if text.is_empty() { "–".into() } else { text })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn dates_as_people_type_them() {
        let today = NaiveDate::from_ymd_opt(2027, 1, 20).unwrap();
        let d = |y, m, d| NaiveDate::from_ymd_opt(y, m, d);
        for (s, want) in [("13.1.", d(2027, 1, 13)), ("13.01.27", d(2027, 1, 13)), ("130127", d(2027, 1, 13)), ("1301", d(2027, 1, 13)), ("13.1.2026", d(2026, 1, 13)), ("2026-12-31", d(2026, 12, 31)), ("24.12.", d(2026, 12, 24)), ("gestern", d(2027, 1, 19)), ("31.2.", None), ("abc", None), ("", None), ("1.2.3.4", None), ("13.1.1", d(2001, 1, 13)), ("13.1.123", None)] {
            assert_eq!(parse_date(s, today), want, "{s}");
        }
    }

    #[::core::prelude::v1::test]
    fn amounts_use_the_currency_of_the_receipt() {
        let today = NaiveDate::from_ymd_opt(2027, 1, 20).unwrap();
        assert_eq!(read(Field::Gross, "1.200", "JPY", today), Ok(Change::Gross(Some(1200))));
        assert_eq!(read(Field::Euro, "12,5", "JPY", today), Ok(Change::Euro(Some(1250))));
        assert_eq!(read(Field::Tip, " ", "EUR", today), Ok(Change::Tip(None)));
        assert!(read(Field::Gross, "zwölf", "EUR", today).is_err() && read(Field::Date, "morgen", "EUR", today).is_err());
    }
}
