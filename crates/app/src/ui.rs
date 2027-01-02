//! The controls everything is made of.

use crate::theme::{BRAND, CONTROL, Look as _, PANEL, RADIUS, Type as _, alpha, glide};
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
        .px(px(12.))
        .gap(px(7.))
        .items_center()
        .justify_center()
        .rounded(px(RADIUS))
        .border_1()
        .border_color(transparent_black())
        .text_size(px(13.5))
        .line_height(px(20.))
        .strong()
        .whitespace_nowrap()
        .cursor_pointer()
        .tab_index(0)
        .role(Role::Button)
        .focus_visible(|s| s.border_color(t.accent));
    let lifted = |b: Stateful<Div>| b.active(|s| s.opacity(0.8));
    match kind {
        Kind::Primary => lifted(b).bg(t.primary).border_color(t.primary_line).text_color(t.on_primary).hover(|s| s.bg(t.primary_hover)).focus_visible(|s| s.border_color(t.ink)),
        Kind::Danger => lifted(b).bg(t.danger).text_color(t.on_accent).hover(|s| s.bg(alpha(t.danger, 0.88))).focus_visible(|s| s.border_color(t.ink)),
        Kind::Plain => lifted(b).bg(t.raised).border_color(t.line_strong).text_color(t.ink).hover(|s| s.bg(if t.dark { rgb(0x242625).into() } else { t.paper }).border_color(alpha(t.ink, 0.28))),
        Kind::Quiet => b.text_color(t.muted).hover(|s| s.bg(t.hover).text_color(t.ink)),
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

/// The name of a column or of a figure, in capitals with room between them: see [`badge`].
pub fn meta(text: &str) -> Div {
    div().flex().flex_shrink_0().whitespace_nowrap().meta().gap(px(0.5)).children(text.to_uppercase().chars().map(|c| if c == ' ' { div().w(px(6.)) } else { div().child(c.to_string()) }))
}

/// A key to press, as it is written on the keyboard.
pub fn kbd(text: impl Into<SharedString>, cx: &App) -> Div {
    let t = cx.look();
    div().flex().flex_shrink_0().h(px(18.)).px(px(5.)).items_center().rounded(px(4.)).border_1().border_color(t.line_strong).text_color(t.muted).meta().text_size(px(10.5)).child(text.into())
}

/// The main modifier with another key: "Strg K", "⌘K".
pub fn keys(key: &str) -> String {
    if cfg!(target_os = "macos") { format!("⌘{key}") } else { format!("Strg {key}") }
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
    if on { b.bg(t.primary).border_color(t.primary_line).child(icon("check").size(px(12.)).text_color(t.on_primary)) } else { b.border_color(t.line_strong).bg(t.card) }
}

/// Where a value stands that can be changed: like text until the pointer is there, with the accent around it
/// while it has the keyboard.
pub fn field_shell(id: impl Into<ElementId>, focused: bool, doubtful: bool, cx: &App) -> Stateful<Div> {
    let t = cx.look();
    let (rest, hover) = if doubtful { (t.warn_soft, t.warn_soft) } else { (transparent_black(), t.hover) };
    shell(id, focused, rest, hover, transparent_black(), cx)
}

/// The same with a ground of its own, where it does not stand in a row with its name: the search, an answer.
pub fn box_shell(id: impl Into<ElementId>, focused: bool, cx: &App) -> Stateful<Div> {
    let t = cx.look();
    shell(id, focused, t.surface, t.surface, t.line_strong, cx)
}

const FIELD: &str = "field";

fn shell(id: impl Into<ElementId>, focused: bool, rest: Hsla, hover: Hsla, line: Hsla, cx: &App) -> Stateful<Div> {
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
        .border_color(if focused { t.accent } else { line })
        .bg(if focused { t.raised } else { rest })
        .body()
        .text_color(t.ink)
        .when(!focused, |d| d.hover(|s| s.bg(hover)))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tone {
    Plain,
    Good,
    /// Somebody has to do something.
    Warn,
    Bad,
}

/// Where something stands: its coins say it already, the word says it exactly. In a
/// `column` the words stand below each other, however many coins there are.
pub fn standing(text: &'static str, tone: Tone, coins: AnyElement, column: bool, cx: &App) -> Div {
    let t = cx.look();
    let color = match tone {
        Tone::Warn => t.warn,
        Tone::Bad => t.danger,
        _ => t.mid,
    };
    div().flex().flex_shrink_0().items_center().gap(px(6.)).whitespace_nowrap().text_color(color).child(div().flex().flex_shrink_0().when(column, |d| d.w(px(18.))).child(coins)).child(text)
}

/// What somebody or something is besides its name, in one word.
pub fn badge(text: &str, tone: Tone, cx: &App) -> Div {
    let t = cx.look();
    let (bg, line, fg) = match tone {
        Tone::Plain => (t.card, t.line_strong, t.mid),
        Tone::Good => (t.good_soft, t.good_line, t.accent),
        Tone::Warn => (t.warn_soft, t.warn_line, t.warn),
        Tone::Bad => (alpha(t.danger, 0.08), alpha(t.danger, 0.4), t.danger),
    };
    // letter by letter, because small capitals need more room between them than the font gives
    div()
        .flex()
        .flex_shrink_0()
        .h(px(18.))
        .items_center()
        .px(px(7.))
        .gap(px(0.6))
        .rounded(px(9.))
        .border_1()
        .border_color(line)
        .bg(bg)
        .text_color(fg)
        .text_size(px(10.))
        .line_height(px(12.))
        .strong()
        .whitespace_nowrap()
        .children(text.to_uppercase().chars().map(|c| if c == ' ' { div().w(px(3.)) } else { div().child(c.to_string()) }))
}

/// The initials of a person in a colour that stays theirs.
pub fn who(id: &str, name: &str, size: f32, cx: &App) -> Div {
    // background and letters, light and dark
    const COLORS: [[u32; 4]; 5] = [[0xccead8, 0x1c4732, 0x2a4436, 0xc8e7d5], [0xf3ddc5, 0x513716, 0x4b3926, 0xf0dac2], [0xd0e3fc, 0x273e5c, 0x2f3e52, 0xcde0f9], [0xeed9f2, 0x4b3251, 0x47364a, 0xead6ef], [0xe2e4c6, 0x3f4017, 0x3e3f26, 0xdfe1c3]];
    // the lowest bits of this hash hardly differ between similar ids
    let n = id.bytes().fold(0x811c_9dc5_u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193)) >> 8;
    let [light, on_light, dark, on_dark] = COLORS[n as usize % COLORS.len()];
    let (bg, fg) = if cx.look().dark { (dark, on_dark) } else { (light, on_light) };
    div().flex().flex_shrink_0().size(px(size)).items_center().justify_center().rounded_full().bg(rgb(bg)).text_color(rgb(fg)).text_size(px(size * 0.44)).line_height(px(size)).font_weight(FontWeight::SEMIBOLD).child(initials(name))
}

/// Of the first and the last name.
fn initials(name: &str) -> String {
    let mut words = name.split_whitespace().filter_map(|w| w.chars().find(|c| c.is_alphanumeric()));
    let first = words.next();
    first.into_iter().chain(words.next_back()).flat_map(char::to_uppercase).collect()
}

/// How much of something is done, from 0 to 1.
pub fn ring(share: f32, cx: &App) -> impl IntoElement + use<> {
    let (rest, done) = (cx.look().line_strong, cx.look().accent);
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            crate::coin::arc(b.center(), 5.75, share.clamp(0., 1.), 1., 2.5, rest, window);
            if share > 0. {
                crate::coin::arc(b.center(), 5.75, 0., share.min(1.), 2.5, done, window);
            }
        },
    )
    .size(px(16.))
    .flex_shrink_0()
}

/// What a category looks like, asked for only here: later a category can bring its own.
pub fn category_icon(id: &str) -> &'static str {
    match id {
        "" => "fill/receipt",
        "fahrt" => "fill/train-simple",
        "uebernachtung" => "fill/bed",
        "bewirtung" => "fill/fork-knife",
        "verpflegung" => "fill/coffee",
        "tanken" => "fill/gas-pump",
        "parken" => "fill/letter-circle-p",
        "buero" => "fill/package",
        "technik" => "fill/laptop",
        "porto" => "fill/envelope-simple",
        "telefon" => "fill/phone",
        "weiterbildung" => "fill/graduation-cap",
        _ => "fill/tag",
    }
}

/// Values that belong together, one below the other with hairlines between them.
pub fn card(rows: Vec<Div>, cx: &App) -> Div {
    let t = cx.look();
    let last = rows.len().saturating_sub(1);
    // the corners of a coloured row would stick out
    div().flex().flex_col().rounded(px(PANEL)).border_1().border_color(t.line).bg(t.card).children(rows.into_iter().enumerate().map(|(i, r)| r.when(i > 0, |r| r.border_t_1().border_color(t.line)).when(i == 0, |r| r.rounded_t(px(PANEL - 1.))).when(i == last, |r| r.rounded_b(px(PANEL - 1.)))))
}

pub fn panel(cx: &App) -> Div {
    let t = cx.look();
    div().flex().flex_col().w_full().min_w_0().rounded(px(PANEL)).border_1().border_color(t.line).bg(t.card)
}

pub use crate::coin::spinner;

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
        let (bg, fg) = inverse(t);
        div().pt(px(4.)).child(div().max_w(px(320.)).px(px(8.)).py(px(4.)).rounded(px(RADIUS - 1.)).bg(bg).text_color(fg).font_family(crate::theme::FONT).small().child(self.0.clone()))
    }
}

/// Short words over everything else: dark in the light look, a lighter grey in the dark one.
pub fn inverse(t: &crate::theme::Tokens) -> (Hsla, Hsla) {
    if t.dark { (rgb(0x343736).into(), t.ink) } else { (t.ink, t.surface) }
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
    div().flex().flex_col().rounded(px(PANEL)).border_1().border_color(t.line_strong).bg(t.raised).text_color(t.ink).font_family(crate::theme::FONT).body().shadow(vec![BoxShadow { color: t.shadow, offset: point(px(0.), px(12.)), blur_radius: px(36.), spread_radius: px(-8.), inset: false }])
}

/// Two or three choices side by side, of which one is on. The plate below it slides to where it is needed.
pub fn segments(id: &'static str, labels: &[&'static str], on: usize, pick: impl Fn(usize, &mut Window, &mut App) + 'static, cx: &App) -> Div {
    let t = cx.look().clone();
    let pick = std::rc::Rc::new(pick);
    let n = labels.len().max(1) as f32;
    let plate = div()
        .absolute()
        .top_0()
        .bottom_0()
        .w(relative(1. / n))
        .rounded(px(RADIUS - 1.5))
        .bg(if t.dark { rgb(0x2e3130).into() } else { t.raised })
        .shadow(vec![BoxShadow { color: alpha(t.shadow, 0.5), offset: point(px(0.), px(1.)), blur_radius: px(2.), spread_radius: px(0.), inset: false }])
        .with_spring(SharedString::from(format!("{id}-plate")), SpringAnimation::new(SpringConfig::new(420., 38., 1.)).to(on as f32), move |d, x| d.left(relative(x / n)));
    // all as wide as the widest, so that the plate fits each of them
    let choices = div().relative().grid().grid_cols(labels.len() as u16).h_full().children(labels.iter().enumerate().map(|(i, l)| {
        let pick = pick.clone();
        div()
            .id((id, i))
            .occlude()
            .flex()
            .h_full()
            .px(px(13.))
            .items_center()
            .justify_center()
            .whitespace_nowrap()
            .rounded(px(RADIUS - 1.5))
            .text_size(px(13.5))
            .line_height(px(20.))
            .strong()
            .cursor_pointer()
            .tab_index(0)
            .border_1()
            .border_color(transparent_black())
            .focus_visible(|s| s.border_color(t.accent))
            .map(|d| if i == on { d.text_color(t.ink) } else { d.text_color(t.muted).hover(|s| s.text_color(t.ink)) })
            .child(*l)
            .on_click(move |_, w, cx| pick(i, w, cx))
    }));
    div().flex().flex_shrink_0().h(px(CONTROL)).p(px(2.)).rounded(px(RADIUS)).bg(t.selected).child(div().relative().h_full().child(plate).child(choices))
}

/// The parts of a page, one of them shown, each with how much there is in it. The line below it grows out of its middle.
pub fn tabs(id: &'static str, labels: Vec<(&'static str, usize)>, on: usize, pick: impl Fn(usize, &mut Window, &mut App) + 'static, cx: &App) -> Div {
    let t = cx.look().clone();
    let pick = std::rc::Rc::new(pick);
    div().flex().flex_shrink_0().gap(px(24.)).border_b_1().border_color(t.line).children(labels.into_iter().enumerate().map(|(i, (l, n))| {
        let pick = pick.clone();
        let line = (i == on).then(|| {
            div().absolute().left_0().right_0().bottom(px(-1.)).flex().justify_center().child(
                div().h(px(2.)).bg(t.ink).with_animation(SharedString::from(format!("{id}-line-{i}")), Animation::new(Duration::from_millis(240)).with_easing(glide), |d, x| d.w(relative(0.3 + 0.7 * x)).opacity(x)),
            )
        });
        div()
            .id((id, i))
            .relative()
            .flex()
            .h(px(40.))
            .items_center()
            .gap(px(7.))
            .whitespace_nowrap()
            .strong()
            .cursor_pointer()
            .tab_index(0)
            .role(Role::Tab)
            .text_color(if i == on { t.ink } else { t.muted })
            .hover(|s| s.text_color(t.ink))
            .focus_visible(|s| s.text_color(t.accent))
            .child(l)
            .child(div().digits().small().font_weight(FontWeight::NORMAL).text_color(t.muted).child(n.to_string()))
            .children(line)
            .on_click(move |_, w, cx| pick(i, w, cx))
    }))
}

/// Comes in softly, from `dy` below its place. Plays once for each `id`.
pub fn enter<E: IntoElement + Styled + 'static>(e: E, id: impl Into<ElementId>, ms: u64, dy: f32) -> AnimationElement<E> {
    e.with_animation(id, Animation::new(Duration::from_millis(ms)).with_easing(glide), move |e, x| e.opacity(x).top(px(dy * (1. - x))))
}

/// The coins of the icon without its ground, and beside them the name of the app in its own type. Both in the color of
/// the text. `short`: only the coins, where there is no room for more.
pub fn wordmark(size: f32, short: bool, cx: &App) -> Div {
    let ink = cx.look().ink;
    let high = (size * 0.87).round();
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(high * 0.4))
        .child(svg().path("app/coins.svg").flex_shrink_0().w(px(high * 66. / 42.)).h(px(high)).text_color(ink))
        // the typeface stands low in its line: lifted until its capital is level with the middle of the coins
        .when(!short, |d| d.child(div().relative().top(px(size * -0.065)).font_family(BRAND).font_weight(FontWeight::SEMIBOLD).text_size(px(size)).line_height(px(size * 1.3)).whitespace_nowrap().text_color(ink).child("Groschen")))
}

/// A figure that stands for itself: its name, the amount and a few words about it. What is added to it leads somewhere.
pub fn stat(id: impl Into<ElementId>, name: impl Into<SharedString>, value: impl IntoElement, note: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
    let t = cx.look();
    let note = note.into();
    panel(cx)
        .id(id)
        .flex_1()
        .px(px(18.))
        .py(px(15.))
        .gap(px(4.))
        .child(div().truncate().text_color(t.muted).child(name.into()))
        .child(div().figure().digits().whitespace_nowrap().overflow_hidden().child(value))
        .when(!note.is_empty(), |d| d.child(div().truncate().small().digits().text_color(t.muted).child(note)))
}

/// In a table: the name of a column of this width, or what stands in it. Figures stand on the right.
pub fn cell(w: f32, right: bool) -> Div {
    div().flex().w(px(w)).flex_shrink_0().items_center().when(right, |d| d.justify_end().digits())
}

/// What an entry of a table is, on a small plate in front of it.
pub fn plate(name: &str, cx: &App) -> Div {
    let t = cx.look();
    div().flex().flex_shrink_0().size(px(32.)).items_center().justify_center().rounded(px(RADIUS)).bg(t.selected).text_color(t.mid).child(icon(name))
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

#[cfg(test)]
mod tests {
    #[::core::prelude::v1::test]
    fn initials_are_of_the_first_and_the_last_name() {
        assert_eq!(["Anna Beispiel", "anna", "Anna Maria von Beispiel", "", " (Öz) "].map(super::initials), ["AB", "A", "AB", "", "Ö"]);
    }
}
