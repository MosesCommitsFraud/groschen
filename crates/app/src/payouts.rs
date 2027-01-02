//! For admins: who gets how much back, and what was paid when. Groschen moves no money, it only keeps the books on it.

use crate::desk::{Desk, Page};
use crate::list::Place;
use crate::theme::{BAR, EDGE, Look as _, PANEL, Type as _, alpha};
use crate::ui::*;
use chrono::{Datelike as _, NaiveDate};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_model::payout::{self, Due};
use groschen_model::{Action, Payout, Trip, format, new_id, overview};
use std::collections::BTreeSet;

const WIDTH: Pixels = px(1040.);

#[derive(Clone, Debug, PartialEq)]
pub enum Chosen {
    /// What this person is waiting for.
    Due(String),
    /// A payout there was.
    Paid(String),
}

#[derive(Default)]
pub struct Payouts {
    pub open: Option<Chosen>,
    /// What is not paid this time.
    left_out: BTreeSet<String>,
}

/// "1 Beleg, 2 Reisen"
fn count(p: &Payout) -> String {
    let n = |n: usize, one: &str, more: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {more}")),
    };
    [n(p.receipts.len(), "Beleg", "Belege"), n(p.trips.len(), "Reise", "Reisen")].into_iter().flatten().collect::<Vec<_>>().join(", ")
}

pub fn day_of(at: i64) -> NaiveDate {
    chrono::DateTime::from_timestamp(at, 0).unwrap_or_default().with_timezone(&chrono::Local).date_naive()
}

impl Desk {
    fn all_due(&self) -> std::collections::BTreeMap<String, Due> {
        payout::due(&self.state.receipts, &self.state.trips.iter().collect::<Vec<_>>(), &self.state.rates)
    }

    /// Everybody who gets something, by name.
    pub fn dues(&self) -> Vec<Due> {
        let mut l: Vec<_> = self.all_due().into_values().filter(|d| d.payout.count() > 0).collect();
        l.sort_by_cached_key(|d| self.state.person_name(&d.payout.person).to_lowercase());
        l
    }

    pub fn due_of(&self, person: &str) -> Due {
        self.all_due().remove(person).unwrap_or_default()
    }

    /// Newest first.
    pub fn paid(&self) -> Vec<Payout> {
        payout::payouts(&self.state.receipts, &self.state.trips)
    }

    fn name_of(&self, person: &str) -> String {
        Some(self.state.person_name(person)).filter(|n| !n.is_empty()).unwrap_or("Ohne Namen").into()
    }

    /// Of these receipts and trips everything that is due, one payout for each person.
    pub fn pay_these(&mut self, ids: &[String], window: &mut Window, cx: &mut Context<Self>) {
        let (mut sum, mut names, mut undo) = (0, vec![], vec![]);
        for d in self.dues() {
            let mut p = d.payout;
            p.receipts.retain(|(id, _)| ids.contains(id));
            p.trips.retain(|(id, _)| ids.contains(id));
            if p.count() == 0 {
                continue;
            }
            p.id = new_id();
            let (id, total, name) = (p.id.clone(), p.total(), self.name_of(&p.person));
            if self.act(Action::Pay(p), cx) {
                sum += total;
                names.push(name);
                undo.push(Action::Unpay { payout: id });
            }
        }
        if let [first, rest @ ..] = &names[..] {
            let to = if rest.is_empty() { first.clone() } else { format!("{} Personen", names.len()) };
            self.toast(format!("{} an {to} ausgezahlt", format::money(sum, "EUR")), Some(undo), cx);
            self.list.picked.clear();
        }
        self.choose_payout_if_gone(window);
        self.refresh(window, cx);
    }

    /// The money did not go out after all. Asked first when it is about more than what one is looking at.
    pub fn unpay(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.paid().into_iter().find(|p| p.id == id) else { return };
        let text = format!("{} an {} vom {}. {} {} danach wieder zum Auszahlen bereit.", format::money(p.total(), "EUR"), self.name_of(&p.person), format::date(day_of(p.at)), count(&p), if p.count() == 1 { "steht" } else { "stehen" });
        self.confirm(
            "Auszahlung zurücknehmen?",
            text,
            "Zurücknehmen",
            move |this, w, cx| {
                this.act(Action::Unpay { payout: id.clone() }, cx);
                if this.page == Page::Payouts {
                    this.choose_payout(Some(Chosen::Due(p.person.clone())), cx);
                    this.choose_payout_if_gone(w);
                }
                this.refresh(w, cx);
            },
            window,
            cx,
        );
    }

    pub fn choose_payout(&mut self, c: Option<Chosen>, cx: &mut Context<Self>) {
        self.payouts.open = c;
        self.payouts.left_out.clear();
        cx.notify();
    }

    /// Keeps something open beside the list, where there is room for both.
    pub fn choose_payout_if_gone(&mut self, window: &Window) {
        let (dues, paid) = (self.dues(), self.paid());
        let there = match &self.payouts.open {
            Some(Chosen::Due(p)) => dues.iter().any(|d| d.payout.person == *p),
            Some(Chosen::Paid(id)) => paid.iter().any(|p| p.id == *id),
            None => false,
        };
        if there {
            return;
        }
        self.payouts.left_out.clear();
        self.payouts.open = if self.is_narrow(window) { None } else { dues.first().map(|d| Chosen::Due(d.payout.person.clone())).or(paid.first().map(|p| Chosen::Paid(p.id.clone()))) };
    }

    /// From a receipt, a trip or a person.
    pub fn go_to_payout(&mut self, c: Chosen, window: &mut Window, cx: &mut Context<Self>) {
        self.choose_payout(Some(c), cx);
        self.go(Page::Payouts, window, cx);
    }

    // ---- drawing

    pub fn render_payouts(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let d = div().flex().flex_1().min_h_0().w_full().bg(t.surface);
        let (dues, paid) = (self.dues(), self.paid());
        let one = self.is_narrow(window);
        let detail = match &self.payouts.open {
            Some(Chosen::Due(p)) => dues.iter().find(|d| d.payout.person == *p).map(|d| self.due_page(d, one, cx)),
            Some(Chosen::Paid(id)) => paid.iter().find(|p| p.id == *id).map(|p| self.paid_page(p, one, cx)),
            None => None,
        };
        let list = self.payout_list(&dues, &paid, cx);
        match detail {
            Some(e) if one => d.child(e),
            _ if one => d.child(list.flex_1()),
            e => d.child(list.w(px(self.list_width(window))).flex_shrink_0().border_r_1().border_color(t.line)).child(e.unwrap_or_else(|| div().flex_1().h_full())),
        }
    }

    fn payout_list(&self, dues: &[Due], paid: &[Payout], cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let total: i64 = dues.iter().map(|d| d.payout.total()).sum();
        let below = match dues.len() {
            0 => "Nichts offen".to_string(),
            1 => format!("1 Person, {}", format::money(total, "EUR")),
            n => format!("{n} Personen, {}", format::money(total, "EUR")),
        };
        let row = |id: ElementId, p: &Payout, second: String, chosen: Chosen, cx: &mut Context<Self>| {
            let t = cx.look().clone();
            let on = self.payouts.open.as_ref() == Some(&chosen);
            let name = self.name_of(&p.person);
            let unsent = p.receipts.iter().chain(&p.trips).any(|(i, _)| self.state.unsent.contains(i));
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(12.))
                .h(px(58.))
                .mx(px(16.))
                .px(px(EDGE - 16.))
                .rounded(px(8.))
                .tab_index(0)
                .focus_visible(|s| s.bg(t.hover))
                .map(|d| if on { d.bg(t.selected) } else { d.hover(|s| s.bg(t.hover)) })
                .child(who(&p.person, &name, 32., cx))
                .child(div().flex_1().min_w_0().child(div().truncate().strong().child(name)).child(div().truncate().small().text_color(t.muted).child(second)))
                .when(unsent && matches!(chosen, Chosen::Paid(_)), |d| d.child(icon("cloud-arrow-up").size(px(14.)).text_color(t.muted)))
                .child(div().digits().flex_shrink_0().child(format::money(p.total(), "EUR")))
                .on_click(cx.listener(move |this, _, _, cx| this.choose_payout(Some(chosen.clone()), cx)))
        };
        let open: Vec<_> = dues.iter().enumerate().map(|(i, d)| row(("due", i).into(), &d.payout, count(&d.payout), Chosen::Due(d.payout.person.clone()), cx)).collect();
        let done: Vec<_> = paid.iter().enumerate().map(|(i, p)| row(("paid", i).into(), p, format!("{}, {}", format::date(day_of(p.at)), count(p)), Chosen::Paid(p.id.clone()), cx)).collect();
        // what the server did not accept concerns no receipt one could look at
        let there = |id: &str| self.state.receipt(id).is_some() || self.state.trip(id).is_some();
        let failures: Vec<_> = self.state.failures.iter().filter(|f| !there(&f.target)).cloned().map(|f| {
            div().flex().gap(px(8.)).mx(px(16.)).mb(px(8.)).px(px(EDGE - 16.)).py(px(8.)).rounded(px(8.)).bg(alpha(t.danger, 0.06)).text_color(t.danger).child(div().flex_1().min_w_0().child(format!("Nicht übernommen: {}", f.text))).child(div().id(SharedString::from(f.id.clone())).cursor_pointer().child(icon("x")).on_click(cx.listener(move |this, _, _, _| this.client.dismiss(&f.id))))
        }).collect();
        div().flex().flex_col().h_full().min_w_0().child(self.page_head("Auszahlen", below, cx)).child(
            div()
                .id("payouts")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .pb(px(12.))
                .children(failures)
                .children(open)
                .when(!done.is_empty(), |d| d.child(div().px(px(EDGE)).pt(px(16.)).pb(px(6.)).small().text_color(t.muted).child("Ausgezahlt")))
                .children(done),
        )
    }

    fn payout_bar(&self, p: &Payout, below: String, one: bool, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let name = self.name_of(&p.person);
        let close = icon_button("payout-close", "x", "Schließen (Esc)", cx).on_click(cx.listener(|this, _, _, cx| this.choose_payout(None, cx)));
        div()
            .flex()
            .h(px(BAR))
            .flex_shrink_0()
            .items_center()
            .gap(px(10.))
            .pl(px(EDGE))
            .pr(px(14.))
            .border_b_1()
            .border_color(t.line)
            .child(who(&p.person, &name, 24., cx))
            .child(div().min_w_0().truncate().title().child(name))
            .child(div().flex_1().min_w_0().truncate().text_color(t.muted).child(below))
            .children(one.then_some(close))
    }

    /// Trips and receipts, one below the other. `choose`: with a box to leave something out.
    fn payout_items(&self, p: &Payout, choose: bool, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let span = |t: &Trip| if t.start.date() == t.end.date() { format::date(t.start.date()) } else { format!("{} bis {}", format::date(t.start.date()), format::date(t.end.date())) };
        // id, name, what is below it, worth, whether it is a trip
        let trips = p.trips.iter().map(|(id, c)| {
            let (name, when) = self.state.trip(id).map(|t| (crate::trips::name(t), span(t))).unwrap_or_default();
            (id, name, format!("Verpflegung, {when}"), *c, true)
        });
        let mut receipts: Vec<_> = p.receipts.iter().collect();
        receipts.sort_by_key(|(id, _)| (std::cmp::Reverse(self.state.receipt(id).map(overview::day_of)), id));
        let receipts = receipts.into_iter().map(|(id, c)| {
            let r = self.state.receipt(id);
            let category = r.and_then(|r| self.state.lists.category(&r.fields.category)).map(str::to_string);
            let second = r.map(|r| format::date(overview::day_of(r))).into_iter().chain(category).collect::<Vec<_>>().join(", ");
            (id, r.map(|r| r.title().to_string()).unwrap_or_default(), second, *c, false)
        });
        let n = p.count();
        let rows: Vec<_> = trips.chain(receipts).enumerate().map(|(i, (id, name, second, cents, trip))| {
            let (on, out, go) = (!self.payouts.left_out.contains(id), id.clone(), id.clone());
            let sign = if trip { "fill/suitcase-rolling" } else { self.state.receipt(id).map_or("fill/receipt", |r| category_icon(&r.fields.category)) };
            div()
                .id(("payout-item", i))
                .flex()
                .items_center()
                .gap(px(12.))
                .h(px(56.))
                .px(px(14.))
                .when(i == 0, |d| d.rounded_t(px(PANEL - 1.)))
                .when(i + 1 == n, |d| d.rounded_b(px(PANEL - 1.)))
                .when(i > 0, |d| d.border_t_1().border_color(t.line))
                .cursor_pointer()
                .tab_index(0)
                .focus_visible(|s| s.bg(t.hover))
                .hover(|s| s.bg(t.hover))
                .when(choose, |d| {
                    d.child(div().id(("payout-tick", i)).p(px(6.)).ml(px(-6.)).role(Role::CheckBox).child(checkbox(on, cx)).on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if !this.payouts.left_out.remove(&out) {
                            this.payouts.left_out.insert(out.clone());
                        }
                        cx.notify();
                    })))
                })
                .child(plate(sign, cx))
                .child(div().flex_1().min_w_0().when(!on, |d| d.opacity(0.5)).child(div().truncate().strong().child(name)).child(div().truncate().small().text_color(t.muted).child(second)))
                .child(div().digits().strong().flex_shrink_0().when(!on, |d| d.text_color(t.muted).line_through()).child(format::money(cents, "EUR")))
                .on_click(cx.listener(move |this, _, w, cx| {
                    if trip {
                        this.go(Page::Trips, w, cx);
                        this.show_trip(Some(go.clone()), w, cx);
                    } else {
                        this.go_to_receipt(go.clone(), w, cx);
                    }
                }))
        }).collect();
        div().flex().flex_col().px(px(EDGE)).py(px(20.)).max_w(WIDTH).child(panel(cx).children(rows))
    }

    fn payout_foot(&self, p: &Payout, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        div().flex().h(px(BAR)).flex_shrink_0().items_center().gap(px(8.)).px(px(EDGE)).border_t_1().border_color(t.line).child(div().strong().digits().child(format::money(p.total(), "EUR"))).child(div().flex_1().min_w_0().truncate().text_color(t.muted).child(count(p)))
    }

    /// What is paid when the button is pressed now.
    fn chosen_due(&self, d: &Due) -> Payout {
        let keep = |l: &[(String, i64)]| l.iter().filter(|(id, _)| !self.payouts.left_out.contains(id)).cloned().collect();
        Payout { receipts: keep(&d.payout.receipts), trips: keep(&d.payout.trips), ..d.payout.clone() }
    }

    fn due_page(&self, d: &Due, one: bool, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let p = self.chosen_due(d);
        let none = p.count() == 0;
        let person = p.person.clone();
        let waits = (d.unchecked_count > 0).then(|| {
            let sum = if d.unchecked > 0 { format!(", {}", format::money(d.unchecked, "EUR")) } else { String::new() };
            let text = format!("{} noch nicht geprüft{sum}", d.unchecked_count);
            div().flex().items_center().gap(px(8.)).px(px(EDGE)).pb(px(16.)).max_w(WIDTH).text_color(t.muted).child(div().flex_1().min_w_0().child(text)).child(button("due-look", Kind::Quiet, cx).mr(px(-12.)).child("Ansehen").on_click(cx.listener(move |this, _, w, cx| this.go_place(Place::Person(person.clone()), w, cx))))
        });
        let ids: Vec<String> = p.receipts.iter().chain(&p.trips).map(|(id, _)| id.clone()).collect();
        let pay = disabled(button("pay", Kind::Primary, cx), none).child("Ausgezahlt").tip("Vermerkt, dass das Geld überwiesen oder bar ausgezahlt ist").when(!none, |b| b.on_click(cx.listener(move |this, _, w, cx| this.pay_these(&ids, w, cx))));
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(self.payout_bar(&p, String::new(), one, cx))
            .child(div().id(SharedString::from(format!("due-{}", p.person))).flex_1().min_h_0().overflow_y_scroll().child(self.payout_items(&d.payout, true, cx)).children(waits))
            .child(self.payout_foot(&p, cx).child(pay))
    }

    fn paid_page(&self, p: &Payout, one: bool, cx: &mut Context<Self>) -> Div {
        let id = p.id.clone();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(self.payout_bar(p, format!("Ausgezahlt am {}", format::date(day_of(p.at))), one, cx))
            .child(div().id(SharedString::from(format!("paid-{}", p.id))).flex_1().min_h_0().overflow_y_scroll().child(self.payout_items(p, false, cx)))
            .child(self.payout_foot(p, cx).child(button("unpay", Kind::Plain, cx).child("Zurücknehmen").on_click(cx.listener(move |this, _, w, cx| this.unpay(id.clone(), w, cx)))))
    }

    /// On the page of a person: what they wait for and what they got.
    pub fn money_of(&self, person: &str, cx: &mut Context<Self>) -> Option<Div> {
        if !self.state.all {
            return None;
        }
        let t = cx.look().clone();
        let d = self.due_of(person);
        let paid: Vec<Payout> = self.paid().into_iter().filter(|p| p.person == person).collect();
        let year = self.clock.year();
        let this_year: i64 = paid.iter().filter(|p| day_of(p.at).year() == year).map(Payout::total).sum();
        let receipts = self.state.receipts.iter().filter(|r| r.deleted.is_none() && r.person == person).count();
        let figure = |id: &'static str, label: String, value: String| stat(id, label, value, "", cx).w_auto().min_w(px(170.));
        let (see, pay, add) = (person.to_string(), person.to_string(), person.to_string());
        let shown = paid.len().min(6);
        let rows: Vec<_> = paid.iter().take(6).enumerate().map(|(i, p)| {
            let id = p.id.clone();
            div().id(("person-paid", i)).flex().items_center().gap(px(12.)).h(px(44.)).px(px(14.)).when(i == 0, |d| d.rounded_t(px(PANEL - 1.))).when(i + 1 == shown, |d| d.rounded_b(px(PANEL - 1.))).when(i > 0, |d| d.border_t_1().border_color(t.line)).cursor_pointer().hover(|s| s.bg(t.hover)).child(div().digits().w(px(84.)).flex_shrink_0().text_color(t.muted).child(format::date(day_of(p.at)))).child(div().flex_1().min_w_0().truncate().child(count(p))).child(div().digits().child(format::money(p.total(), "EUR"))).on_click(cx.listener(move |this, _, w, cx| this.go_to_payout(Chosen::Paid(id.clone()), w, cx)))
        }).collect();
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .px(px(EDGE))
                .pt(px(20.))
                .max_w(px(880.))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(16.))
                        .child(figure("person-due", "Auszuzahlen".into(), format::money(d.payout.total(), "EUR")))
                        .child(figure("person-open", "Noch zu prüfen".into(), if d.unchecked_count == 0 { "–".into() } else { format::money(d.unchecked, "EUR") }))
                        .child(figure("person-got", format!("{year} ausgezahlt"), format::money(this_year, "EUR"))),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .when(d.payout.count() > 0, |x| x.child(button("person-pay", Kind::Primary, cx).child("Auszahlen").on_click(cx.listener(move |this, _, w, cx| this.go_to_payout(Chosen::Due(pay.clone()), w, cx)))))
                        .when(receipts > 0, |x| x.child(button("person-receipts", Kind::Plain, cx).child(if receipts == 1 { "1 Beleg".to_string() } else { format!("{receipts} Belege") }).on_click(cx.listener(move |this, _, w, cx| this.go_place(Place::Person(see.clone()), w, cx)))))
                        .child(button("person-add", Kind::Plain, cx).child(icon("plus").size(px(14.))).child("Beleg eintragen").on_click(cx.listener(move |this, _, w, cx| this.open_add_for(Some(add.clone()), w, cx)))),
                )
                .when(!rows.is_empty(), |x| x.child(div().child(div().strong().pb(px(8.)).child("Auszahlungen")).child(panel(cx).children(rows)))),
        )
    }
}
