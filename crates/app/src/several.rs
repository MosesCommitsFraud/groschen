//! What can be done with several receipts at once.

use crate::compose::Purpose;
use crate::desk::Desk;
use crate::popup::Choice;
use crate::theme::{BAR, EDGE, Look as _, Type as _};
use crate::ui::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_model::{Action, Change, Receipt, Status, format, overview};

impl Desk {
    fn picked(&self) -> Vec<&Receipt> {
        self.state.receipts.iter().filter(|r| self.list.picked.contains(&r.id)).collect()
    }

    fn set_status(&mut self, to: Status, from: fn(Status) -> bool, done: &str, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<String> = self.picked().into_iter().filter(|r| from(r.status)).map(|r| r.id.clone()).collect();
        let n = ids.into_iter().filter(|id| self.act(Action::SetStatus { receipt: id.clone(), status: to, text: String::new() }, cx)).count();
        if n > 0 {
            self.say(if n == 1 { format!("1 Beleg {done}") } else { format!("{n} Belege {done}") }, cx);
        }
        self.refresh(window, cx);
    }

    /// Everything that is still empty or different; with a way back to what each of them had.
    fn assign(&mut self, which: &'static str, value: String, window: &mut Window, cx: &mut Context<Self>) {
        let change = |v: String| match which {
            "trip" => Change::Trip(v),
            "category" => Change::Category(v),
            "cost" => Change::CostCenter(v),
            _ => Change::Project(v),
        };
        let owner = (which == "trip").then(|| self.state.trip(&value).map(|t| t.person.clone())).flatten();
        let all: Vec<(String, String)> = self
            .picked()
            .into_iter()
            .filter(|r| self.may_edit(r) && owner.as_ref().is_none_or(|o| *o == r.person))
            .map(|r| {
                let f = &r.fields;
                (r.id.clone(), match which { "trip" => &f.trip, "category" => &f.category, "cost" => &f.cost_center, _ => &f.project }.clone())
            })
            .filter(|(_, old)| *old != value)
            .collect();
        let mut undo = vec![];
        for (receipt, old) in all {
            if self.act(Action::Edit { receipt: receipt.clone(), changes: vec![change(value.clone())] }, cx) {
                undo.push(Action::Edit { receipt, changes: vec![change(old)] });
            }
        }
        if !undo.is_empty() {
            let n = undo.len();
            self.toast(if n == 1 { "1 Beleg geändert".into() } else { format!("{n} Belege geändert") }, Some(undo), cx);
        }
        self.refresh(window, cx);
    }

    pub fn ask_assign(&mut self, which: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let (s, l) = (&self.state, &self.state.lists);
        let mut c: Vec<Choice> = match which {
            "trip" => {
                let owners: Vec<&str> = self.picked().iter().map(|r| r.person.as_str()).collect();
                let mut trips: Vec<_> = s.trips.iter().filter(|t| t.deleted.is_none() && owners.contains(&t.person.as_str())).collect();
                trips.sort_by_key(|t| std::cmp::Reverse(t.start));
                trips.iter().map(|t| Choice::new(&t.id, &t.title).detail(if s.all { s.person_name(&t.person).to_string() } else { format::date(t.start.date()) })).collect()
            }
            "category" => l.categories.iter().filter(|c| !c.retired).map(|c| Choice::new(&c.id, &c.name)).collect(),
            "cost" => l.cost_centers.iter().filter(|c| !c.retired).map(|c| Choice::new(&c.id, c.label())).collect(),
            _ => {
                let mut names: Vec<&String> = l.projects.iter().filter(|p| !p.retired).map(|p| &p.name).chain(s.receipts.iter().map(|r| &r.fields.project)).filter(|p| !p.is_empty()).collect();
                names.sort_by_key(|n| n.to_lowercase());
                names.dedup();
                names.into_iter().map(|n| Choice::new(n, n)).collect()
            }
        };
        c.push(Choice::new("", match which { "trip" => "Keine Reise", "category" => "Keine Kategorie", "cost" => "Keine Kostenstelle", _ => "Kein Projekt" }).icon("x").line());
        self.choose("several", c, "", which == "project", move |this, v, w, cx| this.assign(which, v.into(), w, cx), window, cx);
    }

    fn open_several(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let all = self.picked();
        let edit = all.iter().any(|r| self.may_edit(r));
        let mut c = vec![];
        if self.state.me.admin && all.iter().any(|r| r.status == Status::Checked) {
            c.push(Choice::new("refund", "Erstattet").icon("check-circle"));
        }
        c.push(Choice::new("export", "Zusammenstellen").icon("export"));
        if edit {
            c.push(Choice::new("trip", "Reise").icon("suitcase-rolling").line());
            c.push(Choice::new("category", "Kategorie").icon("tag"));
            c.push(Choice::new("cost", "Kostenstelle").icon("hash"));
            c.push(Choice::new("project", "Kunde oder Projekt").icon("folder-simple"));
        }
        if all.iter().any(|r| !r.status.is_closed()) {
            c.push(Choice::new("delete", "Löschen").icon("trash").detail("Entf").danger().line());
        }
        self.choose(
            "several",
            c,
            "",
            false,
            |this, v, w, cx| match v {
                "refund" => this.set_status(Status::Refunded, |s| s == Status::Checked, "erstattet", w, cx),
                "export" => this.export_list(w, cx),
                "trip" => this.ask_assign("trip", w, cx),
                "category" => this.ask_assign("category", w, cx),
                "cost" => this.ask_assign("cost", w, cx),
                "project" => this.ask_assign("project", w, cx),
                _ => {
                    let ids = this.chosen_receipts();
                    this.remove(ids, w, cx)
                }
            },
            window,
            cx,
        );
    }

    /// Below the list while several are chosen: how many, what they add up to, and what can be done with them.
    pub fn several_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.list.picked.is_empty() {
            return None;
        }
        let t = cx.look().clone();
        let all = self.picked();
        let (open, checked) = (all.iter().any(|r| !r.status.is_closed()), all.iter().any(|r| r.status == Status::Checked));
        let admin = self.state.me.admin;
        let refund = admin && !open && checked;
        let sum = overview::sum(all.iter().copied());
        Some(
            div()
                .flex()
                .h(px(BAR))
                .flex_shrink_0()
                .items_center()
                .gap(px(8.))
                .px(px(EDGE - 8.))
                .border_t_1()
                .border_color(t.line)
                .child(icon_button("unpick", "x", "Auswahl aufheben", cx).on_click(cx.listener(|this, _, _, cx| {
                    this.list.picked.clear();
                    cx.notify();
                })))
                .child(div().flex_1().min_w_0().flex().gap(px(6.)).whitespace_nowrap().overflow_hidden().child(format!("{} ausgewählt,", sum.count)).child(div().strong().digits().child(format::money(sum.euro, "EUR"))))
                .child(icon_button("several-more", "dots-three", "Mehr", cx).relative().child(self.anchor("several")).on_click(cx.listener(|this, _, w, cx| this.open_several(w, cx))))
                .when(admin && open, |d| {
                    d.child(button("several-ask", Kind::Plain, cx).child("Rückfrage").on_click(cx.listener(|this, _, w, cx| {
                        let ids = this.picked().into_iter().filter(|r| !r.status.is_closed()).map(|r| r.id.clone()).collect();
                        this.compose(Purpose::Question(ids), false, w, cx)
                    })))
                    .child(button("several-check", Kind::Primary, cx).child("Geprüft").on_click(cx.listener(|this, _, w, cx| this.check(w, cx))))
                })
                .when(!admin || refund, |d| d.child(button("several-export", Kind::Plain, cx).child("Zusammenstellen").on_click(cx.listener(|this, _, w, cx| this.export_list(w, cx)))))
                .when(refund, |d| d.child(button("several-refund", Kind::Primary, cx).child("Erstattet").on_click(cx.listener(|this, _, w, cx| this.set_status(Status::Refunded, |s| s == Status::Checked, "erstattet", w, cx))))),
        )
    }
}
