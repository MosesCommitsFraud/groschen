//! What opens under a control: a list to choose from (with search), a menu, or a calendar. There is one at a time,
//! and it has the keyboard while it is open.

use crate::desk::Desk;
use crate::theme::{CONTROL, Look as _, RADIUS, Type as _};
use crate::ui::*;
use chrono::{Datelike, Days, Months, NaiveDate};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use groschen_model::format;
use std::rc::Rc;

#[derive(Clone, Debug, Default)]
pub struct Choice {
    pub value: String,
    pub label: String,
    pub detail: String,
    pub icon: Option<&'static str>,
    pub danger: bool,
    /// Begins a new group.
    pub line: bool,
}

impl Choice {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self { value: value.into(), label: label.into(), ..Default::default() }
    }
    pub fn icon(self, name: &'static str) -> Self {
        Self { icon: Some(name), ..self }
    }
    pub fn detail(self, text: impl Into<String>) -> Self {
        Self { detail: text.into(), ..self }
    }
    pub fn danger(self) -> Self {
        Self { danger: true, ..self }
    }
    pub fn line(self) -> Self {
        Self { line: true, ..self }
    }
}

type Pick = Rc<dyn Fn(&mut Desk, &str, &mut Window, &mut Context<Desk>)>;

enum What {
    List { choices: Vec<Choice>, current: String, query: Option<Entity<InputState>>, free: bool },
    Calendar { chosen: Option<NaiveDate> },
}

pub struct Popup {
    pub key: SharedString,
    under: Bounds<Pixels>,
    what: What,
    index: usize,
    day: NaiveDate,
    pick: Pick,
    focus: FocusHandle,
    back: Option<FocusHandle>,
    scroll: ScrollHandle,
    _sub: Option<Subscription>,
}

/// More choices than this get a search field.
const SEARCH_FROM: usize = 9;

fn matching(choices: &[Choice], query: &str, free: bool) -> Vec<Choice> {
    let q = query.trim();
    let words: Vec<String> = q.to_lowercase().split_whitespace().map(Into::into).collect();
    let mut out: Vec<Choice> = choices.iter().filter(|c| { let t = format!("{} {}", c.label, c.detail).to_lowercase(); words.iter().all(|w| t.contains(w)) }).cloned().collect();
    if free && !q.is_empty() && !choices.iter().any(|c| c.label.eq_ignore_ascii_case(q)) {
        out.push(Choice::new(q, format!("„{q}“ übernehmen")).icon("plus"));
    }
    out
}

impl Popup {
    fn shown(&self, cx: &App) -> Vec<Choice> {
        match &self.what {
            What::List { choices, query, free, .. } => matching(choices, &query.as_ref().map(|q| q.read(cx).value().to_string()).unwrap_or_default(), *free),
            What::Calendar { .. } => vec![],
        }
    }
}

impl Desk {
    /// Where the element with this key was drawn last.
    fn under(&self, key: &str, window: &Window) -> Bounds<Pixels> {
        self.anchors.borrow().get(key).copied().unwrap_or(Bounds { origin: window.mouse_position(), size: size(px(0.), px(0.)) })
    }

    #[allow(clippy::too_many_arguments)]
    /// Opens a list under the control `key`. `free`: what is typed can be taken as it is.
    pub fn choose(&mut self, key: impl Into<SharedString>, choices: Vec<Choice>, current: &str, free: bool, pick: impl Fn(&mut Desk, &str, &mut Window, &mut Context<Desk>) + 'static, window: &mut Window, cx: &mut Context<Self>) {
        let search = free || choices.len() >= SEARCH_FROM;
        let query = search.then(|| cx.new(|cx| InputState::new(window, cx).placeholder(if free { "Suchen oder neu eingeben" } else { "Suchen" })));
        let index = choices.iter().position(|c| c.value == current).unwrap_or(0);
        self.show_popup(key.into(), What::List { choices, current: current.into(), query, free }, index, Rc::new(pick), window, cx);
    }

    pub fn pick_date(&mut self, key: impl Into<SharedString>, chosen: Option<NaiveDate>, pick: impl Fn(&mut Desk, NaiveDate, &mut Window, &mut Context<Desk>) + 'static, window: &mut Window, cx: &mut Context<Self>) {
        let pick: Pick = Rc::new(move |d, v, w, cx| {
            if let Ok(day) = v.parse() {
                pick(d, day, w, cx);
            }
        });
        self.show_popup(key.into(), What::Calendar { chosen }, 0, pick, window, cx);
    }

    fn show_popup(&mut self, key: SharedString, what: What, index: usize, pick: Pick, window: &mut Window, cx: &mut Context<Self>) {
        let back = window.focused(cx);
        let focus = cx.focus_handle();
        let mut sub = None;
        if let What::List { query: Some(q), .. } = &what {
            sub = Some(cx.subscribe(q, |this, _, e: &InputEvent, cx| {
                if let (InputEvent::Change, Some(p)) = (e, this.popup.as_mut()) {
                    p.index = 0;
                    cx.notify();
                }
            }));
            q.update(cx, |q, cx| q.focus(window, cx));
        } else {
            window.focus(&focus, cx);
        }
        let day = match &what {
            What::Calendar { chosen: Some(d) } => *d,
            _ => self.today(),
        };
        let scroll = ScrollHandle::new();
        scroll.scroll_to_item(index);
        cx.set_global(crate::ui::MenuOpen);
        self.popup = Some(Popup { under: self.under(&key, window), key, what, index, day, pick, focus, back, scroll, _sub: sub });
        cx.notify();
    }

    pub fn close_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(p) = self.popup.take() {
            cx.remove_global::<crate::ui::MenuOpen>();
            if let Some(b) = p.back {
                window.focus(&b, cx);
            }
            cx.notify();
        }
    }

    fn take_choice(&mut self, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pick) = self.popup.as_ref().map(|p| p.pick.clone()) {
            self.close_popup(window, cx);
            pick(self, value, window, cx);
            cx.notify();
        }
    }

    /// Keys while something is open. They come before all key bindings, because the search field has bound most of
    /// them itself. Returns whether the key was used.
    pub fn popup_key(&mut self, k: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(p) = self.popup.as_ref() else { return false };
        if k.modifiers.control || k.modifiers.alt || k.modifiers.platform {
            return false;
        }
        let key = k.key.as_str();
        if matches!(key, "escape" | "tab") {
            self.close_popup(window, cx);
            return key == "escape";
        }
        if let What::Calendar { .. } = p.what {
            let d = p.day;
            let to = match key {
                "left" => d.checked_sub_days(Days::new(1)),
                "right" => d.checked_add_days(Days::new(1)),
                "up" => d.checked_sub_days(Days::new(7)),
                "down" => d.checked_add_days(Days::new(7)),
                "pageup" => d.checked_sub_months(Months::new(1)),
                "pagedown" => d.checked_add_months(Months::new(1)),
                "enter" | "space" => {
                    self.take_choice(&d.to_string(), window, cx);
                    return true;
                }
                _ => return false,
            };
            if let (Some(to), Some(p)) = (to, self.popup.as_mut()) {
                p.day = to;
            }
            cx.notify();
            return true;
        }
        let shown = p.shown(cx);
        let (i, last) = (p.index, shown.len().saturating_sub(1));
        let to = match key {
            "down" if i >= last => 0,
            "down" => i + 1,
            "up" if i == 0 => last,
            "up" => i - 1,
            "pagedown" => (i + 8).min(last),
            "pageup" => i.saturating_sub(8),
            "enter" => {
                if let Some(c) = shown.get(i) {
                    self.take_choice(&c.value.clone(), window, cx);
                }
                return true;
            }
            _ => return false,
        };
        if let Some(p) = self.popup.as_mut() {
            p.index = to;
            p.scroll.scroll_to_item(to);
        }
        cx.notify();
        true
    }

    pub fn render_popup(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.popup.as_ref()?;
        let body = match &p.what {
            What::List { current, query, .. } => self.list_body(p, current, query.as_ref(), cx),
            What::Calendar { chosen } => self.calendar_body(p, *chosen, cx),
        };
        // upwards when there is more room
        let (below, above) = (window.viewport_size().height - p.under.bottom(), p.under.top());
        let up = below < px(300.) && above > below;
        let (corner, at) = if up { (Anchor::BottomLeft, p.under.origin - point(px(0.), px(4.))) } else { (Anchor::TopLeft, p.under.bottom_left() + point(px(0.), px(4.))) };
        Some(
            deferred(
                div().id("popup-back").absolute().inset_0().occlude().on_mouse_down(MouseButton::Left, cx.listener(|this, _, w, cx| this.close_popup(w, cx))).on_mouse_down(MouseButton::Right, cx.listener(|this, _, w, cx| this.close_popup(w, cx))).child(
                    anchored().anchor(corner).position(at).snap_to_window_with_margin(px(8.)).child(
                        body.id("popup").track_focus(&p.focus).occlude().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
                    ),
                ),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }

    fn list_body(&self, p: &Popup, current: &str, query: Option<&Entity<InputState>>, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let shown = p.shown(cx);
        let none = shown.is_empty();
        let rows = shown.into_iter().enumerate().map(|(i, c)| {
            let value = c.value.clone();
            let on = c.value == current && !current.is_empty();
            div()
                .flex_shrink_0()
                .when(c.line && i > 0, |d| d.mt(px(4.)).pt(px(4.)).border_t_1().border_color(t.line))
                .child(
                    div()
                        .id(("choice", i))
                        .flex()
                        .h(px(CONTROL))
                        .px(px(8.))
                        .gap(px(9.))
                        .items_center()
                        .rounded(px(RADIUS - 1.))
                        .cursor_pointer()
                        .text_color(if c.danger { t.danger } else { t.ink })
                        .when(i == p.index, |d| d.bg(t.field_hover))
                        .when_some(c.icon, |d, n| d.child(icon(n).text_color(if c.danger { t.danger } else { t.muted })))
                        .child(div().flex_1().min_w_0().truncate().child(c.label))
                        .when(!c.detail.is_empty(), |d| d.child(div().pl(px(16.)).small().text_color(t.muted).child(c.detail)))
                        .when(on, |d| d.child(icon("check").text_color(t.accent)))
                        .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                            if let (true, Some(p)) = (*over, this.popup.as_mut())
                                && p.index != i
                            {
                                p.index = i;
                                cx.notify();
                            }
                        }))
                        .on_click(cx.listener(move |this, _, w, cx| this.take_choice(&value, w, cx))),
                )
        });
        let width = p.under.size.width.max(px(200.)).min(px(420.));
        floating(cx)
            .min_w(width)
            .max_w(px(420.))
            .when_some(query, |d, q| d.child(div().flex().h(px(38.)).px(px(12.)).gap(px(8.)).items_center().border_b_1().border_color(t.line).child(icon("magnifying-glass").text_color(t.faint)).child(div().flex_1().min_w_0().child(Input::new(q).appearance(false).px_0().body()))))
            .child(div().id("choices").p(px(4.)).flex().flex_col().max_h(px(320.)).overflow_y_scroll().track_scroll(&p.scroll).children(rows).when(none, |d| d.child(div().px(px(8.)).py(px(6.)).text_color(t.muted).child("Nichts gefunden"))))
    }

    fn calendar_body(&self, p: &Popup, chosen: Option<NaiveDate>, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let today = self.today();
        let first = p.day.with_day(1).unwrap_or(p.day);
        let start = first - Days::new(first.weekday().num_days_from_monday() as u64);
        let cell = || div().flex().size(px(32.)).items_center().justify_center().rounded(px(RADIUS)).digits();
        let turn = |id: &'static str, name: &'static str, tip: &'static str, months: i32, cx: &mut Context<Self>| {
            icon_button(id, name, tip, cx).on_click(cx.listener(move |this, _, _, cx| {
                if let Some(p) = this.popup.as_mut() {
                    let m = Months::new(months.unsigned_abs());
                    p.day = if months < 0 { p.day.checked_sub_months(m) } else { p.day.checked_add_months(m) }.unwrap_or(p.day);
                    cx.notify();
                }
            }))
        };
        floating(cx)
            .p(px(8.))
            .child(div().flex().items_center().pl(px(8.)).pb(px(4.)).child(div().flex_1().strong().child(format::month(first))).child(turn("month-back", "caret-left", "Monat zurück", -1, cx)).child(turn("month-on", "caret-right", "Monat vor", 1, cx)))
            .child(div().flex().children(["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"].map(|d| cell().small().text_color(t.muted).child(d))))
            .children((0..6).map(|week| {
                div().flex().children((0..7).map(|i| {
                    let d = start + Days::new(week * 7 + i);
                    let value = d.to_string();
                    let on = chosen == Some(d);
                    cell()
                        .id(SharedString::from(value.clone()))
                        .cursor_pointer()
                        .border_1()
                        .border_color(if d == p.day && !on { t.accent } else { transparent_black() })
                        .text_color(if d.month() == first.month() { t.ink } else { t.faint })
                        .map(|c| if on { c.bg(t.accent).text_color(t.on_accent) } else { c.hover(|s| s.bg(t.field_hover)) })
                        .when(d == today && !on, |c| c.strong().text_color(t.accent))
                        .child(d.day().to_string())
                        .on_click(cx.listener(move |this, _, w, cx| this.take_choice(&value, w, cx)))
                }))
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn typing_narrows_and_offers_something_new() {
        let c = [Choice::new("k1", "1000 Vertrieb"), Choice::new("k2", "2000 Entwicklung").detail("Nord")];
        let v = |q: &str, free| matching(&c, q, free).into_iter().map(|c| c.value).collect::<Vec<_>>();
        assert_eq!(v("", true), ["k1", "k2"]);
        assert_eq!(v("nord 2", false), ["k2"]);
        assert_eq!(v("Messe", false), Vec::<String>::new());
        assert_eq!(v(" Messe ", true), ["Messe"]);
        assert_eq!(v("1000 vertrieb", true), ["k1"]);
    }
}
