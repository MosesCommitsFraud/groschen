//! For admins: the categories, cost centres and projects everybody chooses from. What is no longer offered stays where
//! it was used.

use crate::desk::Desk;
use crate::theme::{BAR, EDGE, Look as _, Type as _};
use crate::ui::*;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_client::link::proto::Admin;
use groschen_model::{CostCenter, Item, Lists, new_id};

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
    /// Without an id: the one below all others, to enter a new one.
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
        let entering = self.lists.rows.last().is_some_and(|r| [Some(&r.name), r.number.as_ref()].into_iter().flatten().any(|i| i.read(cx).focus_handle(cx).is_focused(window)));
        self.lists.from = self.state.lists.clone();
        let mut all = entries(&self.state.lists, which);
        all.sort_by_key(|e| e.retired);
        // the empty one stands below those that are offered
        let at = all.iter().position(|e| e.retired).unwrap_or(all.len());
        all.insert(at, Entry::default());
        let rows: Vec<Row> = all.into_iter().map(|e| self.list_row(e, which == Which::CostCenters, window, cx)).collect();
        if entering {
            // several one after the other
            rows[at].number.as_ref().unwrap_or(&rows[at].name).update(cx, |i, cx| i.focus(window, cx));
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

    pub fn render_lists(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let one = self.is_narrow(window);
        let which = self.lists.which;
        let side = div()
            .flex()
            .flex_shrink_0()
            .border_color(t.line)
            .map(|d| if one { d.h(px(BAR)).items_center().gap(px(2.)).px(px(EDGE - 8.)).border_b_1() } else { d.flex_col().w(px(260.)).h_full().border_r_1().pl(px(16.)).pr(px(12.)).pb(px(8.)).gap(px(2.)) })
            .children(Which::ALL.into_iter().enumerate().map(|(i, w)| {
                let n = entries(&self.state.lists, w).iter().filter(|e| !e.retired).count();
                div()
                    .id(("which", i))
                    .flex()
                    .h(px(34.))
                    .items_center()
                    .gap(px(8.))
                    .px(px(EDGE - 16.))
                    .rounded(px(7.))
                    .tab_index(0)
                    .focus_visible(|s| s.bg(t.hover))
                    .map(|d| if w == which { d.bg(t.selected) } else { d.hover(|s| s.bg(t.hover)) })
                    .child(div().flex_1().min_w_0().truncate().child(w.label()))
                    .when(!one, |d| d.child(div().text_color(t.muted).digits().child(n.to_string())))
                    .on_click(cx.listener(move |this, _, win, cx| {
                        this.take_lists(win, cx);
                        this.lists.which = w;
                        this.fill_lists(true, win, cx);
                    }))
            }));
        let first_retired = self.lists.rows.iter().position(|r| r.entry.retired);
        let rows: Vec<_> = self.lists.rows.iter().enumerate().map(|(i, r)| {
            let (id, back, fresh) = (r.entry.id.clone(), r.entry.retired, r.entry.id.is_empty());
            let shell = |id: &'static str, s: &Entity<InputState>, cx: &App| {
                let on = s.read(cx).focus_handle(cx).is_focused(window);
                field_shell((id, i), on, false, cx).child(div().flex_1().min_w_0().child(input(s).appearance(false).px_0().body().when(back, |i| i.text_color(t.muted))))
            };
            let turn = icon_button(("retire", i), if back { "arrow-counter-clockwise" } else { "x" }, if back { "Wieder anbieten" } else { "Nicht mehr anbieten" }, cx).when(!back, |b| b.opacity(0.).group_hover("entry", |s| s.opacity(1.)).focus_visible(|s| s.opacity(1.).border_color(t.accent))).on_click(cx.listener(move |this, _, w, cx| this.retire(&id, !back, w, cx)));
            div().when(Some(i) == first_retired, |d| d.child(div().pt(px(20.)).pb(px(8.)).text_color(t.muted).child("Nicht mehr angeboten"))).child(
                div()
                    .group("entry")
                    .flex()
                    .gap(px(6.))
                    .items_center()
                    .when_some(r.number.as_ref(), |d, n| d.child(div().w(px(100.)).flex_shrink_0().digits().flex().child(shell("list-number", n, cx).flex_1())))
                    .child(shell("list-name", &r.name, cx).flex_1())
                    .child(div().w(px(30.)).flex_shrink_0().when(!fresh, |d| d.child(turn))),
            )
        }).collect();
        let body = div().id("lists").flex_1().min_w_0().min_h_0().h_full().overflow_y_scroll().child(div().flex().flex_col().gap(px(4.)).px(px(EDGE - 8.)).pb(px(EDGE)).when(one, |d| d.pt(px(12.))).max_w(px(560.)).children(rows));
        let page = div().flex().flex_1().min_h_0().w_full().when(one, |d| d.flex_col()).child(side).child(body);
        div().flex().flex_col().flex_1().min_h_0().w_full().when(!one, |d| d.child(self.page_head("Listen", "", cx))).child(page)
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
