//! For admins: the categories, cost centres and projects everybody chooses from. What is no longer offered stays where
//! it was used.

use crate::desk::Desk;
use crate::list::Place;
use crate::theme::{CONTROL, EDGE, Look as _, PANEL, Type as _};
use crate::ui::*;
use chrono::Datelike as _;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_client::link::proto::Admin;
use groschen_model::{CostCenter, Item, Lists, Receipt, format, new_id, overview};

/// A line of the table, and its columns.
const LINE: f32 = 50.;
const INSET: f32 = 16.;
const NUMBER: f32 = 110.;
const COUNT: f32 = 90.;
const SUM: f32 = 140.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Which {
    #[default]
    Categories,
    CostCenters,
    Projects,
}

impl Which {
    const ALL: [Which; 3] = [Which::Categories, Which::CostCenters, Which::Projects];

    fn label(self) -> &'static str {
        match self {
            Which::Categories => "Kategorien",
            Which::CostCenters => "Kostenstellen",
            Which::Projects => "Kunden und Projekte",
        }
    }

    fn fresh(self) -> &'static str {
        match self {
            Which::Categories => "Neue Kategorie",
            Which::CostCenters => "Neue Kostenstelle",
            Which::Projects => "Neuer Kunde, neues Projekt",
        }
    }
}

/// All three kinds the same.
#[derive(Clone, Debug, Default, PartialEq)]
struct Entry {
    id: String,
    /// Only cost centres have one.
    number: String,
    name: String,
    retired: bool,
    /// Only categories have one.
    icon: String,
}

struct Row {
    /// Without an id: the one above all others, to enter a new one.
    entry: Entry,
    number: Option<Entity<InputState>>,
    name: Entity<InputState>,
    _subs: Vec<Subscription>,
}

#[derive(Default)]
pub struct ListsPage {
    which: Which,
    rows: Vec<Row>,
    /// What the rows were made from.
    from: Lists,
}

fn entries(l: &Lists, which: Which) -> Vec<Entry> {
    let items = |l: &[Item]| l.iter().map(|i| Entry { id: i.id.clone(), name: i.name.clone(), retired: i.retired, icon: i.icon.clone(), ..Default::default() }).collect();
    match which {
        Which::Categories => items(&l.categories),
        Which::Projects => items(&l.projects),
        Which::CostCenters => l.cost_centers.iter().map(|c| Entry { id: c.id.clone(), number: c.number.clone(), name: c.name.clone(), retired: c.retired, ..Default::default() }).collect(),
    }
}

fn with(l: &Lists, which: Which, all: Vec<Entry>) -> Lists {
    let mut l = l.clone();
    let items = |all: Vec<Entry>| all.into_iter().map(|e| Item { id: e.id, name: e.name, retired: e.retired, icon: e.icon }).collect();
    match which {
        Which::Categories => l.categories = items(all),
        Which::Projects => l.projects = items(all),
        Which::CostCenters => l.cost_centers = all.into_iter().map(|e| CostCenter { id: e.id, number: e.number, name: e.name, retired: e.retired }).collect(),
    }
    l
}

/// What was typed, in place of what was there. An emptied name is not taken: that would leave receipts without one.
fn merged(mut all: Vec<Entry>, typed: &[Entry]) -> Vec<Entry> {
    for t in typed {
        let (number, name) = (t.number.trim(), t.name.trim());
        if name.is_empty() {
            continue;
        }
        if !t.id.is_empty() {
            if let Some(e) = all.iter_mut().find(|e| e.id == t.id) {
                (e.number, e.name) = (number.into(), name.into());
            }
        } else if let Some(e) = all.iter_mut().find(|e| e.name.to_lowercase() == name.to_lowercase() && e.number == number) {
            // entered again instead of brought back
            e.retired = false;
        } else {
            all.push(Entry { id: new_id(), number: number.into(), name: name.into(), ..Default::default() });
        }
    }
    all
}

impl Desk {
    /// One of the lists, from elsewhere.
    pub fn show_list(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.lists.which = Which::ALL.get(i).copied().unwrap_or_default();
        self.go(crate::desk::Page::Lists, window, cx);
    }

    fn list_row(&self, entry: Entry, numbers: bool, window: &mut Window, cx: &mut Context<Self>) -> Row {
        let fresh = entry.id.is_empty();
        let mut subs = vec![];
        let mut input = |value: &str, hint: &'static str, cx: &mut Context<Self>| {
            let i = cx.new(|cx| InputState::new(window, cx).placeholder(hint).default_value(value.to_string()));
            subs.push(cx.subscribe_in(&i, window, move |this, _, e: &InputEvent, window, cx| match e {
                InputEvent::PressEnter { .. } => this.take_lists(window, cx),
                // a new one only with Enter, or its number alone would already count
                InputEvent::Blur if !fresh => this.take_lists(window, cx),
                InputEvent::Focus | InputEvent::Blur => cx.notify(),
                _ => {}
            }));
            i
        };
        let number = numbers.then(|| input(&entry.number, "Nummer", cx));
        let name = input(&entry.name, if fresh { self.lists.which.fresh() } else { "" }, cx);
        Row { entry, number, name, _subs: subs }
    }

    /// Makes the rows anew if the lists have changed, or always.
    pub fn fill_lists(&mut self, always: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !always && self.lists.from == self.state.lists && !self.lists.rows.is_empty() {
            return;
        }
        let which = self.lists.which;
        let entering = self.lists.rows.iter().find(|r| r.entry.id.is_empty()).is_some_and(|r| [Some(&r.name), r.number.as_ref()].into_iter().flatten().any(|i| i.read(cx).focus_handle(cx).is_focused(window)));
        self.lists.from = self.state.lists.clone();
        let mut all = entries(&self.state.lists, which);
        all.sort_by_key(|e| e.retired);
        // always in sight, however long the list is
        all.insert(0, Entry::default());
        let rows: Vec<Row> = all.into_iter().map(|e| self.list_row(e, which == Which::CostCenters, window, cx)).collect();
        if entering {
            // several one after the other
            rows[0].number.as_ref().unwrap_or(&rows[0].name).update(cx, |i, cx| i.focus(window, cx));
        }
        self.lists.rows = rows;
        cx.notify();
    }

    pub fn take_lists(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed: Vec<Entry> = self.lists.rows.iter().map(|r| Entry { number: r.number.as_ref().map(|n| n.read(cx).value().to_string()).unwrap_or_default(), name: r.name.read(cx).value().to_string(), ..r.entry.clone() }).collect();
        let which = self.lists.which;
        let lists = with(&self.state.lists, which, merged(entries(&self.state.lists, which), &typed));
        if lists != self.state.lists {
            self.administer(Admin::PutLists { lists }, "Gespeichert", window, cx);
        }
    }

    /// Esc while something is being typed. False when nothing is.
    pub fn undo_list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let typing = self.lists.rows.iter().flat_map(|r| [Some(&r.name), r.number.as_ref()]).flatten().any(|i| i.read(cx).focus_handle(cx).is_focused(window));
        if typing {
            self.lists.rows.clear();
            self.fill_lists(true, window, cx);
        }
        typing
    }

    fn retire(&mut self, id: &str, retired: bool, window: &mut Window, cx: &mut Context<Self>) {
        let which = self.lists.which;
        let mut all = entries(&self.state.lists, which);
        if let Some(e) = all.iter_mut().find(|e| e.id == id) {
            e.retired = retired;
        }
        self.administer(Admin::PutLists { lists: with(&self.state.lists, which, all) }, if retired { "Wird nicht mehr angeboten" } else { "Wird wieder angeboten" }, window, cx);
    }

    /// The receipts an entry was used for, and what they add up to in this year.
    fn used(&self, which: Which, e: &Entry) -> (usize, i64) {
        let of = |r: &&Receipt| {
            r.deleted.is_none()
                && match which {
                    Which::Categories => r.fields.category == e.id,
                    Which::CostCenters => r.fields.cost_center == e.id,
                    Which::Projects => r.fields.project == e.name,
                }
        };
        let all: Vec<&Receipt> = self.state.receipts.iter().filter(of).collect();
        let year = self.clock.year();
        (all.len(), overview::sum(all.into_iter().filter(|r| overview::day_of(r).year() == year)).euro)
    }

    /// The receipts of one entry.
    fn show_used(&mut self, which: Which, e: &Entry, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_search(window, cx);
        self.clear_filter(cx);
        let f = &mut self.list.filter;
        match which {
            Which::Categories => f.category = Some(e.id.clone()),
            Which::CostCenters => f.cost_center = Some(e.id.clone()),
            Which::Projects => f.project = Some(e.name.clone()),
        }
        self.go_place(Place::All, window, cx);
    }

    fn list_line(&self, i: usize, r: &Row, one: bool, last: bool, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let which = self.lists.which;
        let (id, back, fresh) = (r.entry.id.clone(), r.entry.retired, r.entry.id.is_empty());
        let shell = |id: &'static str, s: &Entity<InputState>, cx: &App| {
            let on = s.read(cx).focus_handle(cx).is_focused(window);
            field_shell((id, i), on, false, cx).child(div().flex_1().min_w_0().child(input(s).appearance(false).px_0().body().when(back, |i| i.text_color(t.muted))))
        };
        let sign = match which {
            _ if fresh => "plus",
            Which::Categories => category_icon(&r.entry.id),
            Which::CostCenters => "hash",
            Which::Projects => "folder-simple",
        };
        let (n, euro) = if fresh { (0, 0) } else { self.used(which, &r.entry) };
        let entry = r.entry.clone();
        let count = cell(COUNT, true).map(|d| if n == 0 { d.text_color(t.faint).child(if fresh { "" } else { "–" }) } else {
            d.child(div().id(("used", i)).px(px(6.)).mr(px(-6.)).rounded(px(5.)).cursor_pointer().text_color(t.mid).hover(|s| s.bg(t.selected).text_color(t.ink)).child(n.to_string()).tip("Diese Belege zeigen").on_click(cx.listener(move |this, _, w, cx| this.show_used(which, &entry, w, cx))))
        });
        let sum = cell(SUM, true).map(|d| if euro == 0 { d.text_color(t.faint).child(if fresh { "" } else { "–" }) } else { d.strong().child(format::money(euro, "EUR")) });
        let turn = icon_button(("retire", i), if back { "arrow-counter-clockwise" } else { "x" }, if back { "Wieder anbieten" } else { "Nicht mehr anbieten" }, cx).when(!back, |b| b.opacity(0.).group_hover("entry", |s| s.opacity(1.)).focus_visible(|s| s.opacity(1.).border_color(t.accent))).on_click(cx.listener(move |this, _, w, cx| this.retire(&id, !back, w, cx)));
        div()
            .group("entry")
            .flex()
            .h(px(LINE))
            .items_center()
            .gap(px(14.))
            .pl(px(INSET))
            .pr(px(10.))
            .when(!last, |d| d.border_b_1().border_color(t.line))
            .map(|d| if fresh { d.bg(t.head) } else { d.hover(|s| s.bg(t.hover)) })
            .child(plate(sign, cx).when(fresh, |d| d.bg(transparent_black()).text_color(t.muted)).when(back, |d| d.opacity(0.55)))
            .when_some(r.number.as_ref(), |d, n| d.child(div().w(px(NUMBER)).flex_shrink_0().digits().flex().child(shell("list-number", n, cx).flex_1())))
            .child(shell("list-name", &r.name, cx).flex_1().when(!fresh, |d| d.strong()))
            .when(!one, |d| d.child(count).child(sum))
            .child(div().w(px(CONTROL)).flex_shrink_0().when(!fresh, |d| d.child(turn)))
    }

    /// A table for each kind of entry, the one to enter something new on top.
    pub fn render_lists(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let one = self.is_narrow(window);
        let which = self.lists.which;
        let me = cx.entity();
        let kinds = Which::ALL.into_iter().map(|w| (w.label(), entries(&self.state.lists, w).iter().filter(|e| !e.retired).count())).collect();
        let kinds = tabs("which", kinds, Which::ALL.iter().position(|w| *w == which).unwrap_or(0), move |i, w, cx| me.update(cx, |this, cx| {
            this.take_lists(w, cx);
            this.lists.which = Which::ALL[i];
            this.fill_lists(true, w, cx);
        }), cx);
        let name = |s: &'static str| div().flex_1().min_w_0().pl(px(8.)).child(meta(s));
        let heads = div()
            .flex()
            .h(px(38.))
            .flex_shrink_0()
            .items_center()
            .gap(px(14.))
            .pl(px(INSET))
            .pr(px(10.))
            .border_b_1()
            .border_color(t.line)
            .bg(t.head)
            .rounded_t(px(PANEL - 1.))
            .text_color(t.muted)
            .child(div().w(px(32.)).flex_shrink_0())
            .when(which == Which::CostCenters, |d| d.child(div().w(px(NUMBER)).pl(px(8.)).flex_shrink_0().child(meta("Nummer"))))
            .child(name("Name"))
            .when(!one, |d| d.child(cell(COUNT, true).child(meta("Belege"))).child(cell(SUM, true).child(meta(&format!("Summe {}", self.clock.year())))))
            .child(div().w(px(CONTROL)).flex_shrink_0());
        let first_retired = self.lists.rows.iter().position(|r| r.entry.retired);
        let n = self.lists.rows.len();
        let rows: Vec<_> = self.lists.rows.iter().enumerate().map(|(i, r)| {
            let head = (Some(i) == first_retired).then(|| div().flex().h(px(38.)).items_center().px(px(INSET)).border_b_1().border_color(t.line).bg(t.head).text_color(t.muted).child(meta("Nicht mehr angeboten")));
            div().children(head).child(self.list_line(i, r, one, i + 1 == n, window, cx))
        }).collect();
        let full = rows.len() as f32 * LINE + if first_retired.is_some() { 76. } else { 38. } + 2.;
        let table = div().flex().flex_col().w_full().flex_1().min_h_0().max_h(px(full)).rounded(px(PANEL)).border_1().border_color(t.line).bg(t.card).child(heads).child(div().id("lists").flex_1().min_h_0().overflow_y_scroll().children(rows));
        let new = button("list-new", Kind::Plain, cx).child(icon("plus").size(px(14.))).child(if one { "Neu" } else { which.fresh() }).on_click(cx.listener(|this, _, w, cx| this.enter_new(w, cx)));
        div().flex().flex_col().flex_1().min_h_0().w_full().child(self.page_head("Listen", "", cx).child(new)).child(div().id("kinds").flex_shrink_0().overflow_x_scroll().px(px(EDGE)).child(kinds)).child(enter(div().flex().flex_col().flex_1().min_h_0().px(px(EDGE)).pt(px(18.)).pb(px(EDGE)).child(table), ("list-in", which as usize), 200, 6.))
    }

    /// Into the line for something new.
    fn enter_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(r) = self.lists.rows.iter().find(|r| r.entry.id.is_empty()) {
            r.number.as_ref().unwrap_or(&r.name).clone().update(cx, |i, cx| i.focus(window, cx));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn typed_names_become_entries() {
        let e = |id: &str, number: &str, name: &str, retired| Entry { id: id.into(), number: number.into(), name: name.into(), retired, ..Default::default() };
        let old = vec![e("a", "10", "Alt", true)];
        assert_eq!(merged(old.clone(), &[e("a", "11", " Neu ", true), e("", "", "", false)]), [e("a", "11", "Neu", true)]);
        // an emptied name keeps the old one
        assert_eq!(merged(old.clone(), &[e("a", "10", "", true)]), old);
        // entering what is there already brings it back
        assert_eq!(merged(old.clone(), &[e("", "10", "alt", false)]), [e("a", "10", "Alt", false)]);
        let more = merged(old, &[e("", "20", "Werkstatt", false)]);
        assert!(more.len() == 2 && !more[1].id.is_empty() && more[1].number == "20");
    }
}
