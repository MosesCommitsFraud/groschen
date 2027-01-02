//! Strg+K: everything there is, by typing. Receipts, pages, trips, people and what can be done.

use crate::compose::Purpose;
use crate::desk::{Desk, Page};
use crate::list::Place;
use crate::theme::{self, Look as _, RADIUS, TITLE_BAR, Type as _};
use crate::ui::*;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_model::{Receipt, format, overview};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq)]
enum Do {
    Add,
    Files,
    Dictate,
    Review,
    Export,
    NewTrip,
    Theme(theme::Choice),
    Everybody(bool),
    Go(Page),
    Settings,
    Place(Place),
    Trip(String),
    Receipt(String),
}

#[derive(Clone, Debug)]
struct Entry {
    group: &'static str,
    icon: &'static str,
    label: String,
    detail: String,
    /// Searched besides what is seen.
    more: &'static str,
    run: Do,
}

pub struct Palette {
    query: Entity<InputState>,
    index: usize,
    back: Option<FocusHandle>,
    scroll: ScrollHandle,
    _sub: Subscription,
}

/// As many receipts as are found at once, and with nothing typed.
const RECEIPTS: usize = 8;
const LATEST: usize = 4;

/// Every word is somewhere in the text, the beginning of the name before the rest.
fn rank(label: &str, rest: &str, words: &[String]) -> Option<u8> {
    let label = label.to_lowercase();
    let all = format!("{label} {}", rest.to_lowercase());
    if !words.iter().all(|w| all.contains(w)) {
        return None;
    }
    Some(match words.first() {
        Some(w) if label.starts_with(w) => 0,
        Some(w) if label.split_whitespace().any(|l| l.starts_with(w.as_str())) => 1,
        _ => 2,
    })
}

impl Desk {
    pub fn open_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // one at a time; and nobody is asked two things at once
        if self.palette.is_some() || self.popup.is_some() || self.dialog.is_some() || self.compose.is_some() || self.export.is_some() || self.state.standing != groschen_client::Standing::Ready {
            return;
        }
        let back = window.focused(cx);
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("Beleg, Seite oder Befehl"));
        let sub = cx.subscribe(&query, |this, _, e: &InputEvent, cx| {
            if let (InputEvent::Change, Some(p)) = (e, this.palette.as_mut()) {
                p.index = 0;
                p.scroll.scroll_to_item(0);
                cx.notify();
            }
        });
        query.update(cx, |q, cx| q.focus(window, cx));
        self.palette = Some(Palette { query, index: 0, back, scroll: ScrollHandle::new(), _sub: sub });
        cx.notify();
    }

    pub fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = self.palette.take() {
            if let Some(b) = p.back {
                window.focus(&b, cx);
            }
            cx.notify();
        }
    }

    fn entries(&self, cx: &App) -> Vec<Entry> {
        let Some(p) = &self.palette else { return vec![] };
        let words: Vec<String> = p.query.read(cx).value().to_lowercase().split_whitespace().map(Into::into).collect();
        let s = &self.state;
        let e = |group, icon, label: &str, more, run| Entry { group, icon, label: label.into(), detail: String::new(), more, run };
        let mut all = vec![e("Befehle", "plus", "Neuer Beleg", "hinzufügen anlegen", Do::Add), e("Befehle", "paperclip", "Datei wählen", "hochladen pdf foto", Do::Files)];
        all[0].detail = keys("N");
        all[1].detail = keys("O");
        if s.dictation {
            all.push(Entry { detail: keys("D"), ..e("Befehle", "microphone", "Diktieren", "sprechen mikrofon", Do::Dictate) });
        }
        if !self.to_review().is_empty() {
            all.push(e("Befehle", "checks", "Belege prüfen", "durchgehen nacheinander", Do::Review));
        }
        all.push(e("Befehle", "export", "Zusammenstellen", "export pdf excel csv", Do::Export));
        all.push(e("Befehle", "suitcase-rolling", "Neue Reise", "anlegen", Do::NewTrip));
        let look = cx.look();
        all.push(if look.dark { e("Befehle", "sun", "Helle Farben", "theme design modus", Do::Theme(theme::Choice::Light)) } else { e("Befehle", "moon", "Dunkle Farben", "theme design modus", Do::Theme(theme::Choice::Dark)) });
        if s.me.admin {
            all.push(if s.all { e("Befehle", "user", "Nur meine Belege", "", Do::Everybody(false)) } else { e("Befehle", "users", "Belege aller zeigen", "", Do::Everybody(true)) });
        }
        all.extend(self.pages().into_iter().map(|p| e("Seiten", p.icon(), p.name(), "gehe zu", Do::Go(p))));
        all.push(e("Seiten", "gear", "Einstellungen", "gehe zu optionen", Do::Settings));
        // whoever pays has a page for it
        let pays = self.pages().contains(&Page::Payouts);
        all.extend(Place::STATES[1..].iter().filter(|p| !pays || **p != Place::Refund).map(|p| e("Seiten", p.icon(), &self.place_name(p), "belege", Do::Place(p.clone()))));
        if !words.is_empty() {
            all.extend(s.trips.iter().filter(|t| t.deleted.is_none()).map(|t| Entry { detail: crate::trips::span(t), ..e("Reisen", "suitcase-rolling", &crate::trips::name(t), "", Do::Trip(t.id.clone())) }));
            if s.all {
                all.extend(s.people.iter().map(|p| e("Personen", "user", &p.name, "belege", Do::Place(Place::Person(p.id.clone())))));
            }
        }
        let mut found: Vec<(u8, Entry)> = all.into_iter().filter_map(|e| rank(&e.label, &format!("{} {}", e.detail, e.more), &words).map(|r| (r, e))).collect();
        // within its group the best comes first; the groups keep their places
        let place = |g: &str| ["Belege", "Befehle", "Seiten", "Reisen", "Personen"].iter().position(|x| *x == g);
        found.sort_by_key(|(r, e)| (place(e.group), *r));
        let mut receipts: Vec<&Receipt> = s.receipts.iter().filter(|r| r.deleted.is_none()).collect();
        overview::sort(&mut receipts);
        let mut hits: Vec<(u8, &Receipt)> = receipts.into_iter().filter_map(|r| {
            let money = r.euro().map(|e| format::money(e, "EUR")).unwrap_or_default();
            let rest = format!("{} {money} {} {} {} {}", r.fields.merchant, r.fields.number, s.person_name(&r.person), s.lists.category(&r.fields.category).unwrap_or(""), r.fields.project);
            rank(r.title(), &rest, &words).map(|k| (k, r))
        }).collect();
        hits.sort_by_key(|h| h.0);
        hits.truncate(if words.is_empty() { LATEST } else { RECEIPTS });
        let hits = hits.into_iter().map(|(_, r)| {
            let detail = [self.short_day(r), r.euro().map(|e| format::money(e, "EUR")).unwrap_or_default()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("   ");
            Entry { group: "Belege", icon: category_icon(&r.fields.category), label: r.title().into(), detail, more: "", run: Do::Receipt(r.id.clone()) }
        });
        // what can be done comes first as long as nothing is looked for
        let rest = found.into_iter().map(|f| f.1);
        if words.is_empty() { rest.chain(hits).collect() } else { hits.chain(rest).collect() }
    }

    fn run_entry(&mut self, what: Do, window: &mut Window, cx: &mut Context<Self>) {
        self.close_palette(window, cx);
        match what {
            Do::Add => self.open_add(window, cx),
            Do::Files => self.choose_files(window, cx),
            Do::Dictate => self.compose(Purpose::New, true, window, cx),
            Do::Review => self.start_review(window, cx),
            Do::Export => self.export_list(window, cx),
            Do::NewTrip => {
                self.go(Page::Trips, window, cx);
                self.new_trip(window, cx);
            }
            Do::Theme(c) => self.set_theme(c, window, cx),
            Do::Everybody(all) => self.switch_all(all, window, cx),
            Do::Go(p) => self.go(p, window, cx),
            Do::Settings => self.open_settings(Default::default(), window, cx),
            Do::Place(p) => self.go_place(p, window, cx),
            Do::Trip(t) => {
                self.go(Page::Trips, window, cx);
                self.show_trip(Some(t), window, cx);
            }
            Do::Receipt(r) => self.go_to_receipt(r, window, cx),
        }
        cx.notify();
    }

    /// Keys while it is open. They come before all others, like those of a menu.
    pub fn palette_key(&mut self, k: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.palette.is_none() {
            return false;
        }
        let key = k.key.as_str();
        if k.modifiers.secondary(cx) && key == "k" {
            self.close_palette(window, cx);
            return true;
        }
        if k.modifiers.control || k.modifiers.alt || k.modifiers.platform {
            return false;
        }
        let found = self.entries(cx);
        let last = found.len().saturating_sub(1);
        let Some(p) = self.palette.as_mut() else { return false };
        p.index = match key {
            "escape" => {
                self.close_palette(window, cx);
                return true;
            }
            "enter" => {
                if let Some(e) = found.get(p.index) {
                    let run = e.run.clone();
                    self.run_entry(run, window, cx);
                }
                return true;
            }
            "down" | "tab" if p.index >= last => 0,
            "down" | "tab" => p.index + 1,
            "up" if p.index == 0 => last,
            "up" => p.index - 1,
            "pagedown" => (p.index + 8).min(last),
            "pageup" => p.index.saturating_sub(8),
            _ => return false,
        };
        p.scroll.scroll_to_item(p.index);
        cx.notify();
        true
    }

    pub fn render_palette(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.palette.as_ref()?;
        let t = cx.look().clone();
        let found = self.entries(cx);
        let none = found.is_empty();
        let mut group = "";
        let rows: Vec<_> = found.into_iter().enumerate().map(|(i, e)| {
            let first = std::mem::replace(&mut group, e.group) != e.group;
            let run = e.run.clone();
            let key = e.group == "Befehle" && !e.detail.is_empty();
            div().flex_shrink_0().when(first, |d| d.child(div().px(px(10.)).pt(px(if i == 0 { 6. } else { 12. })).pb(px(6.)).text_color(t.muted).child(meta(e.group)))).child(
                div()
                    .id(("entry", i))
                    .flex()
                    .h(px(34.))
                    .px(px(10.))
                    .gap(px(10.))
                    .items_center()
                    .rounded(px(RADIUS))
                    .cursor_pointer()
                    .when(i == p.index, |d| d.bg(t.selected))
                    .child(icon(e.icon).text_color(if i == p.index { t.ink } else { t.muted }))
                    .child(div().flex_1().min_w_0().truncate().child(e.label))
                    .when(!e.detail.is_empty(), |d| d.child(if key { kbd(e.detail, cx) } else { div().flex_shrink_0().small().digits().text_color(t.muted).child(e.detail) }))
                    .on_mouse_move(cx.listener(move |this, _, _, cx| {
                        if let Some(p) = this.palette.as_mut().filter(|p| p.index != i) {
                            p.index = i;
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, w, cx| this.run_entry(run.clone(), w, cx))),
            )
        }).collect();
        let size = window.viewport_size();
        let high = (f32::from(size.height) - TITLE_BAR - 130.).clamp(160., 420.);
        let body = floating(cx)
            .w(px((f32::from(size.width) - 32.).min(600.)))
            .child(div().flex().h(px(48.)).px(px(16.)).gap(px(10.)).items_center().border_b_1().border_color(t.line).child(icon("magnifying-glass").text_color(t.muted)).child(div().flex_1().min_w_0().child(input(&p.query).appearance(false).px_0().body())).child(kbd("Esc", cx)))
            .child(div().id("entries").p(px(6.)).flex().flex_col().max_h(px(high)).overflow_y_scroll().track_scroll(&p.scroll).children(rows).when(none, |d| d.child(div().flex().justify_center().py(px(28.)).text_color(t.muted).child("Nichts gefunden"))));
        Some(
            deferred(
                div().id("palette-back").absolute().inset_0().occlude().bg(t.dim).flex().flex_col().items_center().pt(px(TITLE_BAR + 40.)).on_mouse_down(MouseButton::Left, cx.listener(|this, _, w, cx| this.close_palette(w, cx))).child(
                    body.id("palette-box").occlude().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).with_animation("palette-in", Animation::new(Duration::from_millis(160)).with_easing(theme::glide), |d, x| d.opacity(x).mt(px(-8. * (1. - x)))),
                ),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn the_beginning_of_a_name_counts_most() {
        let w = |s: &str| s.split_whitespace().map(String::from).collect::<Vec<_>>();
        assert_eq!(rank("Taxi zum Kunden", "23,50", &w("taxi")), Some(0));
        assert_eq!(rank("Taxi zum Kunden", "23,50", &w("kund 23")), Some(1));
        assert_eq!(rank("Taxi zum Kunden", "Linde", &w("inde")), Some(2));
        assert_eq!(rank("Taxi", "", &w("bahn")), None);
        assert_eq!(rank("Taxi", "", &[]), Some(2));
    }
}
