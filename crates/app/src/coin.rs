//! Coins, flat and seen from the front: where a receipt stands. They turn over when something changes. Also the ring for
//! what takes a while, and figures whose digits roll on when they change.

use crate::setup::{coins::{Disc, Tone}, paint};
use crate::theme::{Look as _, Tokens, Type as _, alpha};
use gpui_kit::*;
use std::f32::consts::{FRAC_PI_2, TAU};
use std::time::Duration;

/// How long a coin takes to turn over when a receipt moves on.
pub const TURN: Duration = Duration::from_millis(620);

/// The same coins as on the phone: a ring while it is read, a pale one as long as nobody has looked, an amber one
/// when somebody has to act, two when it is checked and three when the money is back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Ring,
    Pale,
    Act,
    Bad,
    Checked,
    Refunded,
}

impl Face {
    fn count(self) -> usize {
        match self {
            Face::Checked => 2,
            Face::Refunded => 3,
            _ => 1,
        }
    }

    fn color(self, t: &Tokens) -> Hsla {
        match self {
            Face::Ring | Face::Pale => t.faint,
            Face::Act => t.warn_coin(),
            Face::Bad => t.danger,
            Face::Checked | Face::Refunded => t.coin(),
        }
    }
}

impl Tokens {
    /// Mint as a surface without words on it.
    pub fn coin(&self) -> Hsla {
        if self.dark { rgb(0x35d98f).into() } else { self.primary_line }
    }

    fn warn_coin(&self) -> Hsla {
        if self.dark { self.warn } else { rgb(0xe0962f).into() }
    }
}

/// How much of a coin is seen that has turned by this share of a full round.
fn open(turn: f32) -> f32 {
    let o = (turn * TAU).cos().abs().max(0.12);
    if o > 0.995 { 1. } else { o }
}

fn disc(x: f32, y: f32, r: f32, turn: f32) -> Disc {
    Disc { x, y, r, open: open(turn), lean: FRAC_PI_2, tone: Tone::Front }
}

/// From one coin to the next, in radii.
const STEP: f32 = 1.05;

fn width(n: usize, r: f32) -> f32 {
    2. * r + (n.max(1) - 1) as f32 * r * STEP
}

/// The coins of a status with the radius `r`. `turn`: 0 and 1 show their face, in between they turn over.
pub fn coins(face: Face, r: f32, turn: f32, cx: &App) -> Canvas<()> {
    let color = face.color(cx.look());
    let n = face.count();
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let y = f32::from(b.size.height) / 2.;
            if face == Face::Ring {
                let m = b.origin + point(px(r), px(y));
                let (w, h) = (px((r - 0.75) * open(turn)), px(r - 0.75));
                window.paint_quad(quad(Bounds::new(m - point(w, h), size(w * 2., h * 2.)), w.min(h), transparent_black(), px(1.5), color, BorderStyle::Solid));
                return;
            }
            for i in 0..n {
                // the front one is on the right, the others stand back
                let c = if i + 1 == n { color } else { alpha(color, 0.35 + 0.2 * i as f32) };
                paint(&disc(r + i as f32 * r * STEP, y, r, turn), c, b.origin, window);
            }
        },
    )
    .w(px(width(n, r)))
    .h(px(r * 2.))
    .flex_shrink_0()
}

/// The same, turning over once: for a receipt that has just moved on. `id` has to be another one each time.
pub fn turning(id: impl Into<ElementId>, face: Face, r: f32, cx: &App) -> AnyElement {
    let t = cx.look().clone();
    div()
        .flex_shrink_0()
        .with_animation(id, Animation::new(TURN).with_easing(crate::theme::glide), move |d, x| {
            d.child(frame(face, r, x, &t))
        })
        .into_any_element()
}

/// [`coins`] without the app at hand, as inside an animation.
fn frame(face: Face, r: f32, turn: f32, t: &Tokens) -> Div {
    let (n, color) = (face.count(), face.color(t));
    div().w(px(width(n, r))).h(px(r * 2.)).child(
        canvas(
            |_, _, _| {},
            move |b, _, window, _| {
                for i in 0..n {
                    let c = if i + 1 == n { color } else { alpha(color, 0.35 + 0.2 * i as f32) };
                    paint(&disc(r + i as f32 * r * STEP, r, r, turn), c, b.origin, window);
                }
            },
        )
        .size_full(),
    )
}

/// Something is going on: a thin ring, of which a piece runs around. What takes less than a moment shows none.
pub fn spinner(size: f32, color: Hsla) -> impl IntoElement {
    let wide = (size * 0.1).clamp(1.5, 2.5);
    let r = size * 0.42 - wide / 2.;
    let ring = div().size_full().with_animation("wait", Animation::new(Duration::from_millis(900)).repeat(), move |d, x| {
        d.child(
            canvas(
                |_, _, _| {},
                move |b, _, window, _| {
                    arc(b.center(), r, 0., 1., wide, alpha(color, 0.2), window);
                    arc(b.center(), r, x, x + 0.28, wide, color, window);
                },
            )
            .size_full(),
        )
    });
    div().size(px(size)).flex_shrink_0().child(ring).with_animation("wait-in", Animation::new(Duration::from_millis(450)), |d, x| d.opacity(((x - 0.6) / 0.4).clamp(0., 1.)))
}

/// A piece of a circle; `from` and `to` in turns, clockwise from the top.
pub fn arc(middle: Point<Pixels>, r: f32, from: f32, to: f32, wide: f32, color: Hsla, window: &mut Window) {
    let at = |turn: f32| middle + point(px(r * (turn * TAU).sin()), px(-r * (turn * TAU).cos()));
    let mut p = PathBuilder::stroke(px(wide));
    p.move_to(at(from));
    // in short pieces, because one arc cannot close a circle
    let n = ((to - from) * 24.).ceil().max(1.) as usize;
    for i in 1..=n {
        p.arc_to(point(px(r), px(r)), px(0.), false, true, at(from + (to - from) * i as f32 / n as f32));
    }
    if let Ok(p) = p.build() {
        window.paint_path(p, color);
    }
}

/// A figure whose digits roll on when it changes. `line`: the height of its type.
pub fn rolling(id: &'static str, text: &str, line: f32) -> Div {
    // counted from the right, so that the cents stay the cents when the figure gets longer
    let n = text.chars().count();
    div().flex().h(px(line)).overflow_hidden().digits().whitespace_nowrap().children(text.chars().enumerate().map(|(i, c)| {
        let Some(d) = c.to_digit(10) else { return div().child(c.to_string()).into_any_element() };
        let place = n - i;
        // the ones in front come to rest first
        let spring = SpringConfig::new(150. + 14. * place.min(8) as f32, 25., 1.);
        div()
            .relative()
            .h(px(line))
            .overflow_hidden()
            // holds the width
            .child(div().opacity(0.).child("0"))
            .child(div().absolute().left_0().flex().flex_col().children((0..10).map(|d| div().h(px(line)).child(d.to_string()))).with_spring((id, place), SpringAnimation::new(spring).to(px(-(d as f32) * line)), |d, y| d.top(y)))
            .into_any_element()
    }))
}
