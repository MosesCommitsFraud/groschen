//! What stands around every page: the bar on the left over the whole height, and the strip above the page by which the
//! window is moved.

use crate::desk::{Desk, Drag as _, FOLD, Page};
use crate::list::Place;
use crate::popup::Choice;
use crate::theme::{CONTROL, EDGE, Look as _, RADIUS, RAIL, SIDE, TITLE_BAR, Type as _, alpha, glide};
use crate::ui::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_client::Standing;
use groschen_model::people::Access;

/// An entry on the left.
const ENTRY: f32 = 32.;
/// Around the line between two groups of them.
const GROUP: f32 = 17.;
/// From the edge to the entries. What is left of the folded bar is just wide enough for their icons.
pub const MARGIN: f32 = 8.;
/// More trips than these are only on their own page.
const TRIPS: usize = 6;

/// An entry of the bar on the left. `tip`: its name, where only the
/// icon is seen.
pub fn entry(id: impl Into<ElementId>, on: bool, tip: Option<String>, cx: &App) -> Stateful<Div> {
    let t = cx.look().clone();
    div()
        .id(id)
        .flex()
        .h(px(ENTRY))
        .w_full()
        .flex_shrink_0()
        .overflow_hidden()
        .items_center()
        .gap(px(8.))
        .pl(px(5.))
        .pr(px(8.))
        .rounded(px(RADIUS))
        .border_1()
        .border_color(transparent_black())
        .cursor_pointer()
        .tab_index(0)
        .role(Role::Tab)
        .focus_visible(|s| s.border_color(t.accent))
        .map(|d| if on { d.bg(t.selected).text_color(t.ink).strong() } else { d.text_color(t.mid).hover(|s| s.bg(t.hover).text_color(t.ink)) })
        .when_some(tip, |d, n| d.tip(n))
}

/// What stands in front of an entry, all of them as wide.
pub fn sign(e: impl IntoElement) -> Div {
    div().flex().size(px(20.)).flex_shrink_0().items_center().justify_center().child(e)
}

pub fn glyph(name: &str, color: Hsla) -> Div {
    sign(icon(name).size(px(18.)).text_color(color))
}

pub fn label(s: impl Into<SharedString>) -> Div {
    div().flex_1().min_w_0().truncate().child(s.into())
}

impl Desk {
    /// What is going on besides what one is doing. `short`: without words where the icon says it.
    fn notices(&self, short: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = cx.look().clone();
        let mut all = vec![];
        if let crate::update::Update::Ready(o, _) = &self.update {
            all.push(button("update", Kind::Quiet, cx).occlude().text_color(t.accent).child(icon("arrow-circle-up")).when(!short, |b| b.child("Aktualisieren")).tip(format!("Version {} ist da. Groschen startet dafür kurz neu.", o.version)).on_click(cx.listener(|this, _, w, cx| this.install_update(w, cx))).into_any_element());
        }
        let quiet = || div().flex().h(px(CONTROL)).min_w_0().items_center().gap(px(6.)).px(px(if short { 0. } else { 8. })).text_size(px(13.)).text_color(t.muted);
        if self.state.standing == Standing::Ready && !self.state.online {
            all.push(quiet().id("offline").occlude().flex_shrink_0().child(icon("cloud-slash")).when(!short, |d| d.child("Offline")).tip("Änderungen werden übertragen, sobald der Server erreichbar ist").into_any_element());
        }
        if self.preparing > 0 {
            let text = if self.preparing == 1 { "Datei wird vorbereitet".to_string() } else { format!("{} Dateien werden vorbereitet", self.preparing) };
            all.push(quiet().child(spinner(16., t.coin())).child(div().min_w_0().truncate().child(text)).into_any_element());
        }
        all
    }

    /// The bar of a window that is too narrow for the one on the left, or not connected yet.
    pub fn title_bar(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let mac = cfg!(target_os = "macos");
        let ready = self.state.standing == Standing::Ready;
        // nothing on the system's side of the bar swallows the first click: see `caption`
        div()
            .flex()
            .h(px(TITLE_BAR))
            .flex_shrink_0()
            .items_center()
            .gap(px(8.))
            .drag()
            .pl(px(if mac && !window.is_fullscreen() { 84. } else { 16. }))
            .when(!mac, |d| d.child(wordmark(20., false, cx)))
            .when(ready, |d| d.child(button("pages", Kind::Quiet, cx).occlude().relative().px(px(8.)).text_color(t.ink).child(self.anchor("pages")).child(self.page.name()).child(icon("caret-up-down").size(px(13.)).text_color(t.faint)).on_click(cx.listener(|this, _, w, cx| this.open_pages(w, cx)))))
            .child(div().flex_1().h_full())
            .children(self.notices(true, cx))
            .when(ready, |d| {
                d.child(icon_button("palette", "magnifying-glass", format!("Suchen ({})", keys("K")), cx).occlude().on_click(cx.listener(|this, _, w, cx| this.open_palette(w, cx))))
                    .child(button("add", Kind::Primary, cx).occlude().w(px(CONTROL)).px_0().child(icon("plus").size(px(14.))).tip(format!("Neuer Beleg ({})", keys("N"))).on_click(cx.listener(|this, _, w, cx| this.open_add(w, cx))))
            })
            .child(div().w(px(if mac { 8. } else { 4. })).flex_shrink_0())
            .when(!mac, |d| d.child(caption(window.is_maximized(), cx)))
    }

    /// The strip above the page, by which the window is moved. Where one is says the bar on the left and the heading
    /// of the page, so it only holds what can be done from everywhere.
    pub fn header(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let mac = cfg!(target_os = "macos");
        let folded = self.prefs.folded;
        div()
            .flex()
            .h(px(TITLE_BAR))
            .w_full()
            .flex_shrink_0()
            .items_center()
            .drag()
            // the buttons of a Mac window are wider than the folded bar
            .pl(px(if mac && folded && !window.is_fullscreen() { 84. - RAIL } else { EDGE - 8. }))
            .child(icon_button("fold", "sidebar-simple", format!("{} ({})", if folded { "Leiste ausklappen" } else { "Leiste einklappen" }, keys("B")), cx).occlude().on_click(cx.listener(|this, _, _, cx| this.fold(cx))))
            .child(div().flex_1().min_w(px(16.)).h_full())
            .children(self.notices(false, cx))
            .child(button("add", Kind::Primary, cx).occlude().ml(px(8.)).child(icon("plus").size(px(13.))).child("Neuer Beleg").tip(keys("N")).on_click(cx.listener(|this, _, w, cx| this.open_add(w, cx))))
            .child(div().w(px(if mac { EDGE } else { 12. })).flex_shrink_0())
            .when(!mac, |d| d.child(caption(window.is_maximized(), cx)))
    }

    /// The name of the app, and below it whose receipts these are. Admins choose there between everybody's and their own.
    fn company(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let mac = cfg!(target_os = "macos") && !window.is_fullscreen();
        let (folded, admin) = (self.is_slim(), self.state.me.admin);
        let company = self.state.company.clone();
        // the coins begin where the entries do and are as wide as the folded bar has room for, so they stay put when it folds
        let name = div().flex().items_center().h(px(if mac { 36. } else { TITLE_BAR })).child(wordmark(23., folded, cx));
        let whose = if self.state.all { "Alle Belege" } else { "Nur meine Belege" };
        let (first, second) = if company.is_empty() { (whose.to_string(), "") } else { (company.clone(), if admin { whose } else { "" }) };
        let words = div().flex_1().min_w_0().child(div().truncate().strong().text_color(t.ink).child(first.clone())).when(!second.is_empty(), |d| d.child(div().truncate().small().font_weight(FontWeight::NORMAL).text_color(t.muted).child(second)));
        let row = div()
            .id("company")
            .relative()
            .flex()
            .w_full()
            .h(px(if second.is_empty() { 36. } else { 48. }))
            .items_center()
            .gap(px(8.))
            .pl(px(5.))
            .pr(px(8.))
            .mb(px(8.))
            .rounded(px(RADIUS))
            .border_1()
            .border_color(t.line)
            .bg(t.card)
            .overflow_hidden()
            .child(glyph("buildings", t.muted))
            .when(!folded, |d| d.child(words));
        div()
            .flex_shrink_0()
            .px(px(MARGIN))
            .drag()
            // below the buttons of a Mac window
            .when(mac, |d| d.pt(px(TITLE_BAR - 8.)))
            .child(name)
            .when(admin, |d| {
                d.child(
                    row.occlude()
                        .cursor_pointer()
                        .tab_index(0)
                        .role(Role::Button)
                        .aria_label(first.clone())
                        .hover(|s| s.border_color(t.line_strong))
                        .focus_visible(|s| s.border_color(t.accent))
                        .child(self.anchor("company"))
                        .when(!folded, |d| d.child(icon("caret-up-down").size(px(13.)).text_color(t.faint)))
                        .when(folded, |d| d.tip(first))
                        .on_click(cx.listener(|this, _, w, cx| this.open_company(w, cx))),
                )
            })
            // for everybody else there is nothing to choose
            .when(!admin && !company.is_empty() && !folded, |d| d.child(div().px(px(7.)).pb(px(8.)).truncate().text_color(t.muted).child(company)))
    }

    /// Where the receipts are: by what has to be done, by trip, by person. Folded, only the icons are left. In the
    /// settings their parts stand here instead.
    pub fn sidebar(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.look().clone();
        // while it moves the words are still there, and are cut off or uncovered
        let folded = self.is_slim();
        let settings = self.page == Page::Settings;
        let rows = if settings { self.settings_entries(folded, cx) } else { self.entries_of_pages(cx) };
        let foot = div().flex_shrink_0().p(px(MARGIN)).border_t_1().border_color(t.line).child(
            entry("settings", false, folded.then(|| "Einstellungen".into()), cx).child(glyph("gear", t.muted)).child(label("Einstellungen")).on_click(cx.listener(|this, _, w, cx| this.go(Page::Settings, w, cx))),
        );
        let inner = div()
            .id("side")
            .flex()
            .flex_col()
            .h_full()
            .w(px(if folded { RAIL } else { SIDE } - 1.))
            .flex_shrink_0()
            .child(self.company(window, cx))
            .child(div().id(if settings { "parts" } else { "places" }).flex_1().min_h_0().overflow_y_scroll().px(px(MARGIN)).pb(px(MARGIN)).flex().flex_col().children(rows))
            .when(!settings, |d| d.child(foot));
        let clip = div().flex().h_full().flex_shrink_0().overflow_hidden().bg(t.side).border_r_1().border_color(t.line).child(inner);
        let (from, to) = if self.prefs.folded { (SIDE, RAIL) } else { (RAIL, SIDE) };
        if !self.folding {
            return clip.w(px(to)).into_any_element();
        }
        clip.with_animation(("side-fold", self.folds), Animation::new(FOLD).with_easing(glide), move |d, x| d.w(px(from + (to - from) * x))).into_any_element()
    }

    fn is_slim(&self) -> bool {
        self.prefs.folded && !self.folding
    }

    fn entries_of_pages(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = cx.look().clone();
        let admin = self.state.me.admin;
        let listed = self.page == Page::Receipts;
        let folded = self.is_slim();
        let tip = |s: &str| folded.then(|| s.to_string());
        let mut rows: Vec<AnyElement> = vec![];
        let number = |n: usize, color: Hsla| div().meta().font_weight(FontWeight::NORMAL).text_color(color).child(n.to_string());
        let group = |rows: &mut Vec<AnyElement>| rows.push(div().h(px(GROUP)).flex_shrink_0().flex().flex_col().justify_center().child(div().h(px(1.)).bg(t.line)).into_any_element());
        let page = |page: Page, n: Option<usize>, cx: &mut Context<Self>| {
            let on = self.page == page || page == Page::Home && self.page == Page::Review;
            entry(page.name(), on, tip(page.name()), cx).child(glyph(page.icon(), if on { t.accent } else { t.muted })).child(label(page.name())).children(n.map(|n| number(n, t.warn))).on_click(cx.listener(move |this, _, w, cx| this.go(page, w, cx))).into_any_element()
        };

        rows.push(entry("palette", false, tip("Suchen"), cx).child(glyph("magnifying-glass", t.muted)).child(label("Suchen")).child(kbd(keys("K"), cx)).on_click(cx.listener(|this, _, w, cx| this.open_palette(w, cx))).into_any_element());
        rows.push(page(Page::Home, None, cx));
        if self.state.ai {
            rows.push(page(Page::Ask, None, cx));
        }
        group(&mut rows);
        let mut counts = self.place_counts();
        for (i, place) in Place::STATES.into_iter().enumerate() {
            // whoever pays wants to see people and sums here instead of single receipts
            let pays = place == Place::Refund && admin && self.state.all;
            if pays {
                counts[i] = self.dues().len();
            }
            let on = if pays { self.page == Page::Payouts } else { listed && self.list.place == place };
            let hot = place == Place::Turn && counts[i] > 0;
            let color = if hot { t.warn } else if on { t.accent } else { t.muted };
            let name = if pays { Page::Payouts.name().into() } else { self.place_name(&place) };
            rows.push(entry(SharedString::from(format!("place-{i}")), on, tip(&name), cx).child(glyph(place.icon(), color)).child(label(name)).when(counts[i] > 0 || i == 0, |d| d.child(number(counts[i], if hot { t.warn } else { t.muted }))).on_click(cx.listener(move |this, _, w, cx| if pays { this.go(Page::Payouts, w, cx) } else { this.go_place(place.clone(), w, cx) })).into_any_element());
        }
        if admin && self.state.all {
            rows.push(page(Page::MonthEnd, None, cx));
        }
        group(&mut rows);
        rows.push(page(Page::Trips, None, cx));
        let mut trips: Vec<_> = self.state.trips.iter().filter(|t| t.deleted.is_none()).collect();
        trips.sort_by_key(|t| (std::cmp::Reverse(t.start), &t.id));
        for trip in trips.into_iter().take(TRIPS) {
            let place = Place::Trip(trip.id.clone());
            let on = listed && self.list.place == place;
            let of: Vec<_> = self.state.receipts.iter().filter(|r| r.deleted.is_none() && r.fields.trip == trip.id).collect();
            let done = of.iter().filter(|r| r.status.is_closed()).count();
            let share = if trip.status.is_closed() { 1. } else { done as f32 / of.len().max(1) as f32 };
            let name = self.place_name(&place);
            rows.push(entry(SharedString::from(format!("trip-{}", trip.id)), on, tip(&name), cx).child(sign(ring(share, cx))).child(label(name)).when(!of.is_empty(), |d| d.child(number(of.len(), t.muted))).on_click(cx.listener(move |this, _, w, cx| this.go_place(place.clone(), w, cx))).into_any_element());
        }
        if admin {
            group(&mut rows);
            let waiting = self.waiting();
            rows.push(page(Page::People, (waiting > 0).then_some(waiting), cx));
            if self.state.all {
                for p in &self.state.people {
                    let n = self.state.receipts.iter().filter(|r| r.deleted.is_none() && r.person == p.id).count();
                    let place = Place::Person(p.id.clone());
                    let on = listed && self.list.place == place;
                    if p.access != Access::Active && n == 0 {
                        continue;
                    }
                    rows.push(entry(SharedString::from(format!("person-{}", p.id)), on, tip(&p.name), cx).child(sign(who(&p.id, &p.name, 20., cx))).child(label(p.name.clone())).child(number(n, t.muted)).on_click(cx.listener(move |this, _, w, cx| this.go_place(place.clone(), w, cx))).into_any_element());
                }
            } else {
                rows.push(entry("everybody", false, tip("Belege aller zeigen"), cx).child(glyph("user", t.muted)).child(label("Belege aller zeigen")).on_click(cx.listener(|this, _, w, cx| this.switch_all(true, w, cx))).into_any_element());
            }
            group(&mut rows);
            rows.push(page(Page::Lists, None, cx));
            rows.push(page(Page::Rates, None, cx));
        }
        rows
    }

    /// Admins: everybody's receipts, or only one's own.
    fn open_company(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let c = vec![Choice::new("all", "Alle Belege").icon("users"), Choice::new("mine", "Nur meine Belege").icon("user")];
        self.choose("company", c, if self.state.all { "all" } else { "mine" }, false, |this, v, w, cx| this.switch_all(v == "all", w, cx), window, cx);
    }

    /// All pages in one menu.
    fn open_pages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let n = self.waiting();
        let mut pages = self.pages();
        pages.push(Page::Settings);
        let mut c: Vec<Choice> = pages.iter().map(|p| Choice::new(p.name(), p.name()).icon(p.icon()).detail(if *p == Page::People && n > 0 { format!("{n} neu") } else { String::new() })).collect();
        if self.side_w == 0. && self.state.me.admin && matches!(self.page, Page::Home | Page::Receipts | Page::Trips) {
            c.push(Choice::new("switch", if self.state.all { "Nur meine Belege" } else { "Belege aller zeigen" }).icon("users").line());
        }
        self.choose("pages", c, self.page.name(), false, move |this, v, w, cx| match pages.iter().find(|p| p.name() == v) {
            Some(p) => this.go(*p, w, cx),
            None => this.switch_all(!this.state.all, w, cx),
        }, window, cx);
    }
}

/// Windows' own buttons, 46 px wide like everywhere. The system asks for what lies under the pointer and takes the
/// first area it finds, which is why everything that can be clicked in the bar has to `occlude`. That way the snap
/// layouts appear above the middle one.
fn caption(maximized: bool, cx: &App) -> impl IntoElement + use<> {
    let t = cx.look().clone();
    let b = |id: &'static str, glyph: char, area: WindowControlArea, close: bool| {
        div()
            .id(id)
            .occlude()
            .flex()
            .h_full()
            .w(px(46.))
            .items_center()
            .justify_center()
            .font_family("Segoe Fluent Icons")
            .text_size(px(10.))
            .text_color(t.ink)
            .window_control_area(area)
            .map(|d| if close { d.hover(|s| s.bg(rgb(0xc42b1c)).text_color(white())) } else { d.hover(|s| s.bg(alpha(t.ink, 0.08))) })
            .child(glyph.to_string())
    };
    div().flex().h_full().flex_shrink_0().child(b("minimize", '\u{E921}', WindowControlArea::Min, false)).child(b("maximize", if maximized { '\u{E923}' } else { '\u{E922}' }, WindowControlArea::Max, false)).child(b("close-window", '\u{E8BB}', WindowControlArea::Close, true))
}
