//! The controls everything is made of.

use crate::theme::{CONTROL, Look as _, RADIUS, Type as _, alpha};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::Duration;

/// A Phosphor icon by its name, 16 px unless sized otherwise. Takes the colour of the text around it.
pub fn icon(name: &str) -> component::Icon {
    component::Icon::empty().path(SharedString::from(format!("icons/{name}.svg"))).size(px(16.)).flex_shrink_0()
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// The one thing to do here.
    Primary,
    /// The same, for what cannot be undone.
    Danger,
    /// Everything else with a border.
    Plain,
    /// Only text or icon until the pointer is there.
    Quiet,
}

/// A button; its content is added by the caller. Can be reached with Tab.
pub fn button(id: impl Into<ElementId>, kind: Kind, cx: &App) -> Stateful<Div> {
    let t = cx.look().clone();
    let b = div()
        .id(id)
        .flex()
        .flex_shrink_0()
        .h(px(CONTROL))
        .px(px(10.))
        .gap(px(6.))
        .items_center()
        .justify_center()
        .rounded(px(RADIUS))
        .border_1()
        .border_color(transparent_black())
        .body()
        .strong()
        .whitespace_nowrap()
        .cursor_pointer()
        .tab_index(0)
        .role(Role::Button)
        .focus_visible(|s| s.border_color(t.accent));
    match kind {
        Kind::Primary => b.bg(t.accent).text_color(t.on_accent).hover(|s| s.bg(t.accent_hover)).focus_visible(|s| s.border_color(t.ink)),
        Kind::Danger => b.bg(t.danger).text_color(t.on_accent).hover(|s| s.bg(alpha(t.danger, 0.88))).focus_visible(|s| s.border_color(t.ink)),
        Kind::Plain => b.bg(t.raised).border_color(t.line_strong).text_color(t.ink).hover(|s| s.bg(if t.dark { t.line_strong } else { t.canvas })),
        Kind::Quiet => b.text_color(t.muted).hover(|s| s.bg(t.field_hover).text_color(t.ink)),
    }
}

/// A square button with only an icon and its name as a tip.
pub fn icon_button(id: impl Into<ElementId>, name: &str, tip: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let tip = tip.into();
    button(id, Kind::Quiet, cx).w(px(CONTROL)).px_0().child(icon(name)).aria_label(tip.clone()).tip(tip)
}

pub fn disabled(b: Stateful<Div>, off: bool) -> Stateful<Div> {
    if off { b.opacity(0.4).cursor_default() } else { b }
}

/// A hairline over the whole width.
pub fn rule(cx: &App) -> Div {
    div().h(px(1.)).w_full().flex_shrink_0().bg(cx.look().line)
}

pub fn dot(color: Hsla) -> Div {
    div().size(px(6.)).rounded_full().flex_shrink_0().bg(color)
}

pub fn checkbox(on: bool, cx: &App) -> Div {
    let t = cx.look();
    let b = div().flex().flex_shrink_0().size(px(16.)).items_center().justify_center().rounded(px(4.)).border_1();
    if on { b.bg(t.accent).border_color(t.accent).child(icon("check").size(px(12.)).text_color(t.on_accent)) } else { b.border_color(t.line_strong).bg(t.surface) }
}

/// Where a value stands that can be changed: like text until the pointer is there, with the accent around it
/// while it has the keyboard.
pub fn field_shell(id: impl Into<ElementId>, focused: bool, doubtful: bool, cx: &App) -> Stateful<Div> {
    let t = cx.look();
    let (rest, hover) = if doubtful { (t.warn_soft, t.warn_soft) } else { (transparent_black(), t.field) };
    shell(id, focused, rest, hover, cx)
}

/// The same with a ground of its own, where it does not stand in a row with its name: the search, an answer.
pub fn box_shell(id: impl Into<ElementId>, focused: bool, cx: &App) -> Stateful<Div> {
    let t = cx.look();
    shell(id, focused, t.field, t.field_hover, cx)
}

const FIELD: &str = "field";

/// What a field can do besides being typed in, a calendar or a list: there when the pointer or the keyboard is.
pub fn reveal<E: InteractiveElement + Styled>(e: E, always: bool) -> E {
    if always { e } else { e.opacity(0.).group_hover(FIELD, |s| s.opacity(1.)) }
}

fn shell(id: impl Into<ElementId>, focused: bool, rest: Hsla, hover: Hsla, cx: &App) -> Stateful<Div> {
    let t = cx.look().clone();
    div()
        .id(id)
        .group(FIELD)
        .flex()
        .min_w_0()
        .min_h(px(CONTROL))
        .items_center()
        .gap(px(6.))
        .px(px(7.))
        .rounded(px(RADIUS))
        .border_1()
        .border_color(if focused { t.accent } else { transparent_black() })
        .bg(if focused { t.raised } else { rest })
        .body()
        .text_color(t.ink)
        .when(!focused, |d| d.hover(|s| s.bg(hover)))
}

/// Shows that something is going on, without moving the layout.
pub fn spinner(size: f32, color: Hsla) -> impl IntoElement {
    icon("hourglass-medium").size(px(size)).text_color(color).with_animation("wait", Animation::new(Duration::from_millis(1600)).repeat().with_easing(ease_in_out), |i, d| i.opacity(0.45 + 0.55 * (d * 2. - 1.).abs()))
}

/// Set while a menu or calendar is open.
pub struct MenuOpen;
impl Global for MenuOpen {}

struct TipView(SharedString);

impl Render for TipView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // a menu that has just opened under the pointer comes first
        if cx.has_global::<MenuOpen>() {
            return div();
        }
        let t = cx.look();
        let (bg, fg) = if t.dark { (t.line_strong, t.ink) } else { (t.ink, t.surface) };
        div().pt(px(4.)).child(div().max_w(px(320.)).px(px(8.)).py(px(4.)).rounded(px(RADIUS - 1.)).bg(bg).text_color(fg).font_family(crate::theme::FONT).small().child(self.0.clone()))
    }
}

pub trait Tip: StatefulInteractiveElement + Sized {
    fn tip(self, text: impl Into<SharedString>) -> Self {
        let text = text.into();
        self.tooltip(move |_, cx| cx.new(|_| TipView(text.clone())).into()).tooltip_show_delay(Duration::from_millis(450))
    }
}

impl<E: StatefulInteractiveElement + Sized> Tip for E {}

/// The surface of menus, calendars and dialogs.
pub fn floating(cx: &App) -> Div {
    let t = cx.look();
    div().flex().flex_col().rounded(px(9.)).border_1().border_color(t.line_strong).bg(t.raised).text_color(t.ink).font_family(crate::theme::FONT).body().shadow(vec![BoxShadow { color: t.shadow, offset: point(px(0.), px(8.)), blur_radius: px(28.), spread_radius: px(-6.), inset: false }])
}

/// Two or three choices side by side, of which one is on.
pub fn segments(id: &'static str, labels: &[&'static str], on: usize, pick: impl Fn(usize, &mut Window, &mut App) + 'static, cx: &App) -> Div {
    let t = cx.look().clone();
    let pick = std::rc::Rc::new(pick);
    div().flex().flex_shrink_0().h(px(CONTROL)).p(px(2.)).rounded(px(RADIUS)).bg(t.field_hover).children(labels.iter().enumerate().map(|(i, l)| {
        let pick = pick.clone();
        div()
            .id((id, i))
            .occlude()
            .flex()
            .flex_1()
            .h_full()
            .px(px(11.))
            .items_center()
            .justify_center()
            .whitespace_nowrap()
            .rounded(px(RADIUS - 1.5))
            .body()
            .cursor_pointer()
            .tab_index(0)
            .border_1()
            .border_color(transparent_black())
            .focus_visible(|s| s.border_color(t.accent))
            .map(|d| if i == on { d.bg(if t.dark { t.line_strong } else { t.raised }).text_color(t.ink).strong().shadow(vec![BoxShadow { color: alpha(t.shadow, 0.5), offset: point(px(0.), px(1.)), blur_radius: px(2.), spread_radius: px(0.), inset: false }]) } else { d.text_color(t.muted).hover(|s| s.text_color(t.ink)) })
            .child(*l)
            .on_click(move |_, w, cx| pick(i, w, cx))
    }))
}


/// What a right click in a field offers. The kit's own menu does not speak German.
fn edit_menu(menu: component::native_menu::NativeMenu, _: &mut Window, _: &mut App) -> component::native_menu::NativeMenu {
    use component::input::{Copy, Cut, Paste, SelectAll};
    menu.menu("Ausschneiden", Box::new(Cut)).menu("Kopieren", Box::new(Copy)).menu("Einfügen", Box::new(Paste)).separator().menu("Alles auswählen", Box::new(SelectAll))
}

pub fn input(s: &Entity<component::input::InputState>) -> component::input::Input {
    component::input::Input::new(s).context_menu(edit_menu)
}

pub fn textarea(s: &Entity<component::input::TextareaState>) -> component::input::Textarea {
    component::input::Textarea::new(s).context_menu(edit_menu)
}
