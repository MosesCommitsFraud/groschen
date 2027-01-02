//! Checking one receipt after the other: the receipt, what was read, and one key for "fine". What looks odd comes
//! first. A line below the heading shows how far one has come.

use crate::coin::{Face, coins, turning};
use crate::compose::Purpose;
use crate::desk::{Desk, Page};
use crate::theme::{BAR, EDGE, Look as _, Type as _, alpha};
use crate::ui::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_model::overview::{day_of, sum};
use groschen_model::{Receipt, Status, format};
use std::collections::BTreeSet;

pub struct Review {
    queue: Vec<String>,
    at: usize,
    skipped: BTreeSet<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Left,
    Checked,
    Asked,
    Rejected,
    Skipped,
}

impl Desk {
    /// What can be checked now: nothing is missing and nobody is asked. What looks odd first, then the oldest.
    pub fn to_review(&self) -> Vec<String> {
        if !self.state.me.admin {
            return vec![];
        }
        let mut r: Vec<&Receipt> = self.state.receipts.iter().filter(|r| r.deleted.is_none() && r.status == Status::Open && !r.is_to_fill()).collect();
        r.sort_by_key(|r| (!r.needs_attention(), day_of(r), r.created, &r.id));
        r.into_iter().map(|r| r.id.clone()).collect()
    }

    pub fn start_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let queue = self.to_review();
        if queue.is_empty() {
            return self.say("Es gibt nichts zu prüfen.", cx);
        }
        self.go(Page::Review, window, cx);
        self.list.picked.clear();
        self.review = Some(Review { queue, at: 0, skipped: BTreeSet::new() });
        self.show_reviewed(window, cx);
    }

    /// Before another page is shown.
    pub fn leave_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.review = None;
        self.open(None, window, cx);
        self.leaving = None;
    }

    fn show_reviewed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.review.as_mut() else { return };
        let id = r.queue.get(r.at).cloned();
        self.open(id, window, cx);
        self.leaving = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// On to the next one as soon as the one that is shown is done, whoever did it.
    pub fn go_on_reviewing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.state.clone();
        let Some(r) = self.review.as_mut() else { return };
        let before = r.at;
        while r.queue.get(r.at).is_some_and(|id| state.receipt(id).is_none_or(|x| x.deleted.is_some() || x.status != Status::Open)) {
            r.at += 1;
        }
        if r.at != before {
            self.show_reviewed(window, cx);
        }
    }

    pub fn skip_receipt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.take_all(window, cx);
        let Some(r) = self.review.as_mut() else { return };
        let Some(id) = r.queue.get(r.at).cloned() else { return };
        r.skipped.insert(id);
        r.at += 1;
        self.show_reviewed(window, cx);
        self.go_on_reviewing(window, cx);
    }

    pub fn ask_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.review.as_ref().and_then(|r| r.queue.get(r.at)).cloned() {
            self.compose(Purpose::Question(vec![id]), false, window, cx);
        }
    }

    pub fn turn_down(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.review.as_ref().and_then(|r| r.queue.get(r.at)).cloned() {
            self.compose(Purpose::Reject(vec![id]), false, window, cx);
        }
    }

    fn mark_of(&self, r: &Review, i: usize) -> Mark {
        let id = &r.queue[i];
        match self.state.receipt(id).map(|r| r.status) {
            Some(Status::Question) => Mark::Asked,
            Some(Status::Checked | Status::Refunded) => Mark::Checked,
            Some(Status::Rejected) => Mark::Rejected,
            _ if r.skipped.contains(id) => Mark::Skipped,
            _ => Mark::Left,
        }
    }

    /// Above the receipt: how far one has come, and what it is.
    pub fn review_bar(&self, receipt: &Receipt, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let Some(r) = &self.review else { return div() };
        let n = r.queue.len();
        let part = r.at as f32 / n.max(1) as f32 * 1000.;
        div()
            .relative()
            .flex()
            .h(px(BAR))
            .flex_shrink_0()
            .pl(px(EDGE))
            .pr(px(14.))
            .gap(px(12.))
            .items_center()
            .border_b_1()
            .border_color(t.line)
            .child(div().min_w_0().truncate().title().child(receipt.title().to_string()))
            .child(div().pl(px(6.)).flex_shrink_0().child(self.status(receipt, false, cx)))
            .child(div().flex_1())
            .child(div().flex_shrink_0().digits().text_size(crate::theme::pt(13.)).text_color(t.muted).child(format!("{} von {n}", r.at + 1)))
            .child(button("skip", Kind::Quiet, cx).child("Überspringen").child(kbd("→".to_string(), cx)).on_click(cx.listener(|this, _, w, cx| this.skip_receipt(w, cx))))
            .child(icon_button("end-review", "x", "Beenden (Esc)", cx).on_click(cx.listener(|this, _, w, cx| this.go(Page::Home, w, cx))))
            .child(div().absolute().left_0().bottom(px(-1.)).h(px(2.)).bg(t.coin()).with_spring("review-part", SpringAnimation::new(SpringConfig::new(220., 30., 1.)).to(px(part)), |d, x| d.w(relative(f32::from(x) / 1000.))))
    }

    pub fn review_foot(&self, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let key = |k: &str, on: bool| kbd(k.to_string(), cx).when(on, |d| d.border_color(alpha(t.on_primary, 0.25)).text_color(alpha(t.on_primary, 0.75)));
        div()
            .flex()
            .h(px(BAR))
            .flex_shrink_0()
            .items_center()
            .gap(px(8.))
            .px(px(EDGE))
            .border_t_1()
            .border_color(t.line)
            .child(button("reject", Kind::Quiet, cx).ml(px(-12.)).child("Ablehnen").child(key("A", false)).on_click(cx.listener(|this, _, w, cx| this.turn_down(w, cx))))
            .child(div().flex_1())
            .child(button("ask", Kind::Plain, cx).child("Rückfrage").child(key("R", false)).on_click(cx.listener(|this, _, w, cx| this.ask_back(w, cx))))
            .child(button("check", Kind::Primary, cx).child("Geprüft").child(key("↵", true)).on_click(cx.listener(|this, _, w, cx| this.check(w, cx))))
    }

    pub fn render_review(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let d = div().flex().flex_col().flex_1().min_h_0().w_full();
        if let Some(r) = self.open_receipt().cloned() {
            let w = self.width(window);
            return d.child(self.sheet(&r, w, window, cx));
        }
        let t = cx.look().clone();
        let Some(r) = &self.review else { return d };
        let marks: Vec<Mark> = (0..r.queue.len()).map(|i| self.mark_of(r, i)).collect();
        let n = |m: Mark| marks.iter().filter(|x| **x == m).count();
        let (checked, asked, rejected, skipped) = (n(Mark::Checked), n(Mark::Asked), n(Mark::Rejected), n(Mark::Skipped));
        let total = sum(r.queue.iter().filter_map(|id| self.state.receipt(id)).filter(|r| r.status.is_closed()));
        let title = match (checked, skipped) {
            (0, _) => "Fertig",
            (_, 0) => "Alles geprüft",
            _ => "Fast alles geprüft",
        };
        let mut lines = vec![];
        if checked > 0 {
            lines.push(format!("{} geprüft, {}", if checked == 1 { "1 Beleg".into() } else { format!("{checked} Belege") }, format::money(total.euro, "EUR")));
        }
        if asked > 0 {
            lines.push(if asked == 1 { "1 Rückfrage".into() } else { format!("{asked} Rückfragen") });
        }
        if rejected > 0 {
            lines.push(format!("{rejected} abgelehnt"));
        }
        if skipped > 0 {
            lines.push(format!("{skipped} übersprungen"));
        }
        let sign = if checked > 0 { turning("reviewed", Face::Checked, 14., cx) } else { coins(Face::Pale, 14., 0., cx).into_any_element() };
        d.items_center()
            .justify_center()
            .pb(px(40.))
            .child(sign)
            .child(div().pt(px(20.)).headline().child(title))
            .child(div().pt(px(6.)).flex().flex_col().items_center().digits().text_color(t.muted).children(lines))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .pt(px(20.))
                    .when(skipped > 0, |d| d.child(button("again", Kind::Plain, cx).child("Übersprungene ansehen").on_click(cx.listener(|this, _, w, cx| this.start_review(w, cx)))))
                    .child(if self.state.all {
                        button("to-refund", Kind::Plain, cx).child("Auszahlen").on_click(cx.listener(|this, _, w, cx| this.go(Page::Payouts, w, cx)))
                    } else {
                        button("to-refund", Kind::Plain, cx).child("Zu erstatten").on_click(cx.listener(|this, _, w, cx| this.go_place(crate::list::Place::Refund, w, cx)))
                    })
                    .child(button("home", Kind::Primary, cx).child("Übersicht").on_click(cx.listener(|this, _, w, cx| this.go(Page::Home, w, cx)))),
            )
    }
}
