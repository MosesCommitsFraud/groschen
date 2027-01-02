//! What stands around every page: the bar over the whole width with the way to where one is, and the pages on the left.

use crate::desk::{Desk, Drag as _, Page};
use crate::list::Place;
use crate::popup::Choice;
use crate::theme::{CONTROL, Look as _, RADIUS, RAIL, SIDE, TITLE_BAR, Type as _, alpha};
use crate::ui::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_client::Standing;
use groschen_model::people::Access;
use std::time::Duration;

/// An entry on the left.
const ENTRY: f32 = 32.;
/// Around the line between two groups of them.
const GROUP: f32 = 17.;
/// From the edge to the entries. What is left of the folded bar is just wide enough for their icons.
const MARGIN: f32 = 8.;
/// More trips than these are only on their own page.
const TRIPS: usize = 6;

/// How the bar on the left comes and goes: quick, and without swinging.
const FOLD: SpringConfig = SpringConfig::new(620., 50., 1.);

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
            .when(!mac, |d| d.child(img("app/icon-small.svg").size(px(20.)).flex_shrink_0()).when(!ready, |d| d.child(div().strong().child("Groschen"))))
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

    /// The bar over the whole width, by which the window is moved: company / page / what is open there, and on the
    /// right what can be done from everywhere.
    pub fn header(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let mac = cfg!(target_os = "macos");
        let admin = self.state.me.admin;
        let company = if self.state.company.is_empty() { "Groschen".to_string() } else { self.state.company.clone() };
        let slash = || {
            canvas(|_, _, _| {}, {
                let color = t.line_strong;
                move |b, _, window, _| {
                    let mut p = PathBuilder::stroke(px(1.));
                    p.move_to(b.origin + point(px(1.5), b.size.height));
                    p.line_to(b.origin + point(b.size.width - px(1.5), px(0.)));
                    if let Ok(p) = p.build() {
                        window.paint_path(p, color);
                    }
                }
            })
            .w(px(9.))
            .h(px(16.))
            .mx(px(4.))
            .flex_shrink_0()
        };
        let crumb = |id: &'static str, cx: &App| button(id, Kind::Quiet, cx).occlude().relative().px(px(7.)).min_w_0().flex_shrink_1().text_color(t.ink).child(self.anchor(id));
        let more = || icon("caret-up-down").size(px(13.)).text_color(t.faint);
        let name = |s: String| div().min_w_0().truncate().child(s);
        let open = match self.page {
            Page::Receipts if self.list.place != Place::All => Some(self.place_name(&self.list.place)),
            Page::Trips => self.open_trip().map(crate::trips::name),
            _ => None,
        };
        let me = &self.state.me;
        div()
            .relative()
            .flex()
            .h(px(TITLE_BAR))
            .w_full()
            .flex_shrink_0()
            .items_center()
            .drag()
            .border_b_1()
            .border_color(t.line)
            .pl(px(if mac && !window.is_fullscreen() { 82. } else { 13. }))
            .when(!mac, |d| d.child(img("app/icon-small.svg").size(px(22.)).flex_shrink_0()).child(div().w(px(6.)).flex_shrink_0()))
            .child(crumb("company", cx).max_w(px(240.)).child(name(company)).map(|b| if admin { b.child(more()).on_click(cx.listener(|this, _, w, cx| this.open_company(w, cx))) } else { b.on_click(cx.listener(|this, _, w, cx| this.go(Page::Home, w, cx))) }))
            .child(slash())
            .child(crumb("pages", cx).flex_shrink_0().child(self.page.name()).child(more()).on_click(cx.listener(|this, _, w, cx| this.open_pages(w, cx))))
            .when_some(open, |d, o| d.child(slash()).child(div().min_w_0().px(px(7.)).truncate().text_size(px(13.)).text_color(t.mid).child(o)))
            .child(div().flex_1().min_w(px(16.)).h_full())
            .children(self.notices(false, cx))
            .child(
                div()
                    .id("palette")
                    .occlude()
                    .flex()
                    .h(px(CONTROL))
                    .w(px(220.))
                    .ml(px(6.))
                    .flex_shrink_1()
                    .min_w(px(110.))
                    .pl(px(9.))
                    .pr(px(5.))
                    .gap(px(7.))
                    .items_center()
                    .rounded(px(RADIUS))
                    .border_1()
                    .border_color(t.line_strong)
                    .bg(t.card)
                    .text_size(px(13.))
                    .text_color(t.muted)
                    .cursor_pointer()
                    .tab_index(0)
                    .role(Role::Button)
                    .hover(|s| s.border_color(alpha(t.ink, 0.28)))
                    .focus_visible(|s| s.border_color(t.accent))
                    .child(icon("magnifying-glass").size(px(14.)))
                    .child(div().flex_1().min_w_0().truncate().child("Suchen…"))
                    .child(kbd(keys("K"), cx))
                    .on_click(cx.listener(|this, _, w, cx| this.open_palette(w, cx))),
            )
            .child(button("add", Kind::Primary, cx).occlude().ml(px(8.)).child(icon("plus").size(px(13.))).child("Neuer Beleg").tip(keys("N")).on_click(cx.listener(|this, _, w, cx| this.open_add(w, cx))))
            .child(
                div()
                    .id("me")
                    .occlude()
                    .relative()
                    .flex_shrink_0()
                    .mx(px(10.))
                    .p(px(2.))
                    .rounded_full()
                    .border_1()
                    .border_color(transparent_black())
                    .cursor_pointer()
                    .tab_index(0)
                    .role(Role::Button)
                    .aria_label(me.name.clone())
                    .hover(|s| s.border_color(t.line_strong))
                    .focus_visible(|s| s.border_color(t.accent))
                    .child(self.anchor("me"))
                    .child(who(&me.id, &me.name, 24., cx))
                    .tip(me.name.clone())
                    .on_click(cx.listener(|this, _, w, cx| this.open_me(w, cx))),
            )
            .when(!mac, |d| d.child(caption(window.is_maximized(), cx)))
            .when(self.preparing > 0, |d| d.child(loading(cx)))
    }

    /// Where the receipts are: by what has to be done, by trip, by person. Folded, only the icons are left, and the
    /// rest comes back over the page while the pointer is there.
    pub fn sidebar(&self, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let admin = self.state.me.admin;
        let listed = self.page == Page::Receipts;
        let folded = self.prefs.folded;
        let over = folded && self.side_over;
        // rows are added from top to bottom, so that the plate below the chosen one knows where to go
        let mut rows: Vec<AnyElement> = vec![];
        let (mut y, mut chosen) = (0f32, None);
        let line = |id: SharedString, on: bool, cx: &mut Context<Self>| {
            let t = cx.look().clone();
            div()
                .id(id)
                .relative()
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
                .map(|d| if on { d.text_color(t.ink).strong() } else { d.text_color(t.mid).hover(|s| s.bg(t.hover).text_color(t.ink)) })
        };
        let sign = |e: AnyElement| div().flex().size(px(20.)).flex_shrink_0().items_center().justify_center().child(e);
        let glyph = |name: &str, color: Hsla| sign(icon(name).size(px(18.)).text_color(color).into_any_element());
        let label = |s: String| div().flex_1().min_w_0().truncate().child(s);
        let number = |n: usize, color: Hsla| div().meta().font_weight(FontWeight::NORMAL).text_color(color).child(n.to_string());
        let group = |rows: &mut Vec<AnyElement>, y: &mut f32| {
            rows.push(div().h(px(GROUP)).flex().flex_col().justify_center().child(div().h(px(1.)).bg(t.line)).into_any_element());
            *y += GROUP;
        };
        let page = |page: Page, n: Option<usize>, y: &mut f32, chosen: &mut Option<f32>, cx: &mut Context<Self>| {
            let on = self.page == page || page == Page::Home && self.page == Page::Review;
            if on {
                *chosen = Some(*y);
            }
            *y += ENTRY;
            line(page.name().into(), on, cx).child(glyph(page.icon(), if on { t.accent } else { t.muted })).child(label(page.name().into())).children(n.map(|n| number(n, t.warn))).on_click(cx.listener(move |this, _, w, cx| this.go(page, w, cx))).into_any_element()
        };

        rows.push(page(Page::Home, None, &mut y, &mut chosen, cx));
        if self.state.ai {
            rows.push(page(Page::Ask, None, &mut y, &mut chosen, cx));
        }
        group(&mut rows, &mut y);
        let mut counts = self.place_counts();
        for (i, place) in Place::STATES.into_iter().enumerate() {
            // whoever pays wants to see people and sums here instead of single receipts
            let pays = place == Place::Refund && admin && self.state.all;
            if pays {
                counts[i] = self.dues().len();
            }
            let on = if pays { self.page == Page::Payouts } else { listed && self.list.place == place };
            if on {
                chosen = Some(y);
            }
            let hot = place == Place::Turn && counts[i] > 0;
            let color = if hot { t.warn } else if on { t.accent } else { t.muted };
            let (name, sign) = (if pays { Page::Payouts.name().into() } else { self.place_name(&place) }, glyph(place.icon(), color));
            rows.push(line(format!("place-{i}").into(), on, cx).child(sign).child(label(name)).when(counts[i] > 0 || i == 0, |d| d.child(number(counts[i], if hot { t.warn } else { t.muted }))).on_click(cx.listener(move |this, _, w, cx| if pays { this.go(Page::Payouts, w, cx) } else { this.go_place(place.clone(), w, cx) })).into_any_element());
            y += ENTRY;
        }
        if admin && self.state.all {
            rows.push(page(Page::MonthEnd, None, &mut y, &mut chosen, cx));
        }
        group(&mut rows, &mut y);
        rows.push(page(Page::Trips, None, &mut y, &mut chosen, cx));
        let mut trips: Vec<_> = self.state.trips.iter().filter(|t| t.deleted.is_none()).collect();
        trips.sort_by_key(|t| (std::cmp::Reverse(t.start), &t.id));
        for trip in trips.into_iter().take(TRIPS) {
            let place = Place::Trip(trip.id.clone());
            let on = listed && self.list.place == place;
            if on {
                chosen = Some(y);
            }
            let of: Vec<_> = self.state.receipts.iter().filter(|r| r.deleted.is_none() && r.fields.trip == trip.id).collect();
            let done = of.iter().filter(|r| r.status.is_closed()).count();
            let share = if trip.status.is_closed() { 1. } else { done as f32 / of.len().max(1) as f32 };
            let name = self.place_name(&place);
            rows.push(line(format!("trip-{}", trip.id).into(), on, cx).child(sign(ring(share, cx).into_any_element())).child(label(name)).when(!of.is_empty(), |d| d.child(number(of.len(), t.muted))).on_click(cx.listener(move |this, _, w, cx| this.go_place(place.clone(), w, cx))).into_any_element());
            y += ENTRY;
        }
        if admin {
            group(&mut rows, &mut y);
            let waiting = self.waiting();
            rows.push(page(Page::People, (waiting > 0).then_some(waiting), &mut y, &mut chosen, cx));
            if self.state.all {
                for p in &self.state.people {
                    let n = self.state.receipts.iter().filter(|r| r.deleted.is_none() && r.person == p.id).count();
                    let place = Place::Person(p.id.clone());
                    let on = listed && self.list.place == place;
                    if p.access != Access::Active && n == 0 {
                        continue;
                    }
                    if on {
                        chosen = Some(y);
                    }
                    rows.push(line(format!("person-{}", p.id).into(), on, cx).child(sign(who(&p.id, &p.name, 20., cx).into_any_element())).child(label(p.name.clone())).child(number(n, t.muted)).on_click(cx.listener(move |this, _, w, cx| this.go_place(place.clone(), w, cx))).into_any_element());
                    y += ENTRY;
                }
            } else {
                rows.push(line("everybody".into(), false, cx).child(glyph("user", t.muted)).child(label("Belege aller zeigen".into())).on_click(cx.listener(|this, _, w, cx| this.switch_all(true, w, cx))).into_any_element());
                y += ENTRY;
            }
            group(&mut rows, &mut y);
            rows.push(page(Page::Lists, None, &mut y, &mut chosen, cx));
        }
        let plate = chosen.map(|y| {
            let color = t.selected;
            div().absolute().left_0().right_0().h(px(ENTRY)).rounded(px(RADIUS)).bg(color).with_spring("plate", SpringAnimation::new(SpringConfig::new(520., 42., 1.)).to(px(y)), |d, y| d.top(y))
        });
        let settings = self.page == Page::Settings;
        let foot = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .p(px(MARGIN))
            .border_t_1()
            .border_color(t.line)
            .child(line("settings".into(), settings, cx).when(settings, |d| d.bg(t.selected)).child(glyph("gear", if settings { t.accent } else { t.muted })).child(label("Einstellungen".into())).on_click(cx.listener(|this, _, w, cx| this.go(Page::Settings, w, cx))))
            .child(line("fold".into(), false, cx).child(glyph("sidebar-simple", t.muted)).child(label(if folded { "Leiste ausklappen" } else { "Leiste einklappen" }.into())).on_click(cx.listener(|this, _, _, cx| {
                this.prefs.folded ^= true;
                this.side_over = false;
                this.prefs.save();
                cx.notify();
            })));
        let panel = div()
            .id("side")
            .occlude()
            .absolute()
            .left_0()
            .top_0()
            .bottom_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(t.surface)
            .border_r_1()
            .border_color(t.line)
            .when(over, |d| d.shadow(vec![BoxShadow { color: alpha(t.shadow, 0.7), offset: point(px(8.), px(0.)), blur_radius: px(24.), spread_radius: px(-8.), inset: false }]))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if this.prefs.folded && this.side_over != *over {
                    this.side_over = *over;
                    cx.notify();
                }
            }))
            .child(div().id("places").flex_1().min_h_0().overflow_y_scroll().p(px(MARGIN)).child(div().relative().flex().flex_col().children(plate).children(rows)))
            .child(foot);
        let (holds, shows) = (if folded { RAIL } else { SIDE }, if folded && !over { RAIL } else { SIDE });
        div()
            .relative()
            .h_full()
            .flex_shrink_0()
            .child(div().h_full().with_spring("side-room", SpringAnimation::new(FOLD).to(px(holds)), |d, w| d.w(w)))
            // above the page while it stands over it
            .child(deferred(panel.with_spring("side-width", SpringAnimation::new(FOLD).to(px(shows)), |d, w| d.w(w))).with_priority(1))
    }

    /// Admins: what belongs to the company and not to a receipt.
    fn open_company(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let c = vec![Choice::new("people", "Personen").icon("users"), Choice::new("lists", "Listen").icon("tag"), if self.state.all { Choice::new("switch", "Nur meine Belege").icon("user").line() } else { Choice::new("switch", "Belege aller zeigen").icon("users").line() }];
        self.choose("company", c, "", false, |this, v, w, cx| match v {
            "people" => this.go(Page::People, w, cx),
            "lists" => this.go(Page::Lists, w, cx),
            _ => this.switch_all(!this.state.all, w, cx),
        }, window, cx);
    }

    /// What is about the person at this computer.
    fn open_me(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::theme::Choice as Look;
        let all = [("light", "Hell", "sun", Look::Light), ("dark", "Dunkel", "moon", Look::Dark), ("system", "Wie das System", "desktop", Look::System)];
        let now = all.iter().find(|a| a.3 == self.prefs.theme).map_or("", |a| a.0);
        let mut c: Vec<Choice> = all.iter().map(|a| Choice::new(a.0, a.1).icon(a.2)).collect();
        c.push(Choice::new("settings", "Einstellungen").icon("gear").line());
        self.choose("me", c, now, false, move |this, v, w, cx| match all.iter().find(|a| a.0 == v) {
            Some(a) => this.set_theme(a.3, w, cx),
            None => this.go(Page::Settings, w, cx),
        }, window, cx);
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

/// A short piece of the line below the bar that runs along it while something is being prepared.
fn loading(cx: &App) -> impl IntoElement + use<> {
    const PIECE: f32 = 0.25;
    let color = cx.look().coin();
    div().absolute().bottom(px(-1.)).left_0().right_0().h(px(1.)).overflow_hidden().child(
        div().absolute().top_0().h_full().w(relative(PIECE)).bg(color).with_animation("loading", Animation::new(Duration::from_millis(1400)).repeat().with_easing(ease_in_out), |d, x| d.left(relative(x * (1. + PIECE) - PIECE))),
    )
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
