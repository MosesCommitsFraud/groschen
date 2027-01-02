//! Settings › Darstellung: light, dark or like the system, each as a small picture of the app in its own colours.

use crate::desk::Desk;
use crate::theme::{Choice, Look as _, PANEL, Tokens, Type as _, alpha};
use crate::ui::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

const SCHEMES: [(Choice, &str); 3] = [(Choice::System, "Wie das System"), (Choice::Light, "Hell"), (Choice::Dark, "Dunkel")];
const GAP: f32 = 12.;
/// Around the picture in its tile.
const PAD: f32 = 8.;

/// The app in miniature: the bar with its entries, the large amount, the bars, a few receipts. Measured in hundredths
/// of its width.
fn miniature(t: &Tokens, w: f32) -> Div {
    let u = w / 100.;
    let at = |x: f32, y: f32, w: f32, h: f32| div().absolute().left(px(x * u)).top(px(y * u)).w(px(w * u)).h(px(h * u));
    let word = |x: f32, y: f32, w: f32, c: Hsla| at(x, y, w, 2.2).rounded_full().bg(c);
    let (strong, soft) = (alpha(t.ink, 0.5), alpha(t.ink, 0.18));
    let mut d = div().absolute().top_0().w(px(w)).h_full().bg(t.surface);
    d = d.child(at(0., 0., 26., 70.).bg(t.side).border_r_1().border_color(t.line_strong));
    d = d.child(at(4., 5., 4., 4.).rounded_full().bg(t.coin())).child(word(10., 5.9, 11., strong));
    d = d.child(at(2.5, 13., 21., 6.).rounded(px(2.)).bg(alpha(t.ink, 0.09)));
    for (i, len) in [10., 12., 8., 11., 7.].into_iter().enumerate() {
        let y = 15. + 7. * i as f32;
        d = d.child(at(4.5, y, 2.2, 2.2).rounded_full().bg(if i == 0 { t.coin() } else { soft })).child(word(9., y, len, if i == 0 { strong } else { soft }));
    }
    // what is open, and the one important button
    d = d.child(at(32., 7., 27., 5.).rounded(px(2.)).bg(alpha(t.ink, 0.7))).child(word(32., 14.5, 17., soft));
    d = d.child(at(80., 7., 14., 5.5).rounded(px(2.)).bg(t.primary).border_1().border_color(t.primary_line));
    d = d.child(at(32., 21., 62., 17.).rounded(px(3.)).bg(t.card).border_1().border_color(t.line_strong));
    for (i, h) in [4., 7., 3., 9., 6., 11., 5., 8., 10.].into_iter().enumerate() {
        d = d.child(at(36. + 6.2 * i as f32, 35.5 - h, 3.6, h).bg(if i == 5 { t.coin() } else { soft }));
    }
    d = d.child(at(32., 42., 62., 30.).rounded(px(3.)).bg(t.card).border_1().border_color(t.line_strong));
    for (i, len) in [22., 16., 19.].into_iter().enumerate() {
        let y = 45.5 + 7. * i as f32;
        d = d.child(at(35., y - 0.6, 3.4, 3.4).rounded_full().bg(if i == 0 { t.coin() } else { soft })).child(word(41., y, len, strong)).child(word(83., y, 8., soft));
        if i > 0 {
            d = d.child(at(32., y - 2.8, 62., 0.).h(px(1.)).bg(t.line));
        }
    }
    d
}

impl Desk {
    /// `width`: of all three together.
    pub fn schemes(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let t = cx.look().clone();
        let (light, dark) = (Tokens::light(), Tokens::dark());
        let tile = (width - 2. * GAP) / 3.;
        let w = tile - 2. * PAD - 2.;
        div().flex().gap(px(GAP)).children(SCHEMES.map(|(choice, name)| {
            let on = self.prefs.theme == choice;
            let frame = div().relative().w(px(w)).h(px(w * 0.64)).overflow_hidden().rounded(px(4.));
            let half = || div().absolute().top_0().h_full().w(px(w / 2.)).overflow_hidden();
            let picture = match choice {
                Choice::Light => frame.child(miniature(&light, w).left_0()),
                Choice::Dark => frame.child(miniature(&dark, w).left_0()),
                Choice::System => frame.child(half().left_0().child(miniature(&light, w).left_0())).child(half().right_0().child(miniature(&dark, w).right_0())),
            };
            div()
                .id(name)
                .flex()
                .flex_col()
                .w(px(tile))
                .p(px(PAD))
                .gap(px(8.))
                .rounded(px(PANEL))
                .border_1()
                .border_color(if on { t.accent } else { t.line })
                .bg(t.card)
                .cursor_pointer()
                .tab_index(0)
                .role(Role::RadioButton)
                .aria_label(name)
                .when(!on, |d| d.hover(|s| s.border_color(alpha(t.ink, 0.28))))
                .focus_visible(|s| s.border_color(t.ink))
                .child(picture)
                .child(div().flex().items_center().justify_center().gap(px(5.)).text_color(if on { t.ink } else { t.muted }).when(on, |d| d.strong().child(icon("check").size(px(13.)).text_color(t.accent))).child(div().min_w_0().truncate().child(name)))
                .on_click(cx.listener(move |this, _, w, cx| this.set_theme(choice, w, cx)))
        }))
    }
}
