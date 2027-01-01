//! The coins in the upper part of the setup window: how many there are is the progress. They fall in, hit one another
//! and come to rest; at the end the floor opens, and three of them stay and line up as the icon. Only numbers here,
//! nothing is drawn: see `Setup::hero`.

/// Everything about how the coins feel, in points and seconds.
mod feel {
    pub const GRAVITY: f32 = 2300.;
    /// How much of its speed a coin keeps when it hits something. Metal on metal, not rubber.
    pub const BOUNCE: f32 = 0.35;
    /// Below this speed nothing bounces any more, or a heap never comes to rest.
    pub const QUIET: f32 = 60.;
    pub const FRICTION: f32 = 0.12;
    /// The ground that stays between two coins.
    pub const GAP: f32 = 3.;
    pub const SIZES: [f32; 3] = [14., 19., 25.];
    /// Waiting at the start, and there when all is installed.
    pub const FIRST: usize = 9;
    pub const ALL: usize = 82;
    /// From one coin to the next, at the fastest.
    pub const BETWEEN: f32 = 0.018;
    pub const BURST: f32 = 380.;
    /// Until the row stands, once it starts to form.
    pub const ROW: f32 = 0.5;
}

const STEP: f32 = 1. / 480.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tone {
    Front,
    Behind,
}

/// A coin as it is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disc {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    /// How much of its height is seen: 1 from the front, less while it turns over in the air.
    pub open: f32,
    /// Which way it turns over.
    pub lean: f32,
    pub tone: Tone,
}

/// One of the three of the icon, with the disc in the colour of the ground that cuts the gap to the one behind it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub coin: Disc,
    pub cut: Option<(f32, f32)>,
    /// How far it has taken on the dark colour of the icon's coins, from 0 to 1.
    pub dark: f32,
}

#[derive(Clone, Debug)]
struct Coin {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    r: f32,
    turn: f32,
    spin: f32,
    lean: f32,
    /// Where it was at the beginning of the step.
    from_x: f32,
    from_y: f32,
    /// It has hit something and turns its face to us.
    landed: bool,
    tone: Tone,
}

/// A contact within one step: with another coin, or with a side.
struct Touch {
    a: usize,
    b: Option<usize>,
    nx: f32,
    ny: f32,
    /// How fast they came together, less than nothing for towards each other.
    before: f32,
}

pub struct Coins {
    w: f32,
    h: f32,
    heap: Vec<Coin>,
    /// Left to right, and for how long they have been on their way.
    row: Option<([Coin; 3], f32)>,
    wanted: usize,
    poured: usize,
    since: f32,
    left_over: f32,
    still: f32,
    seed: u32,
}

impl Coins {
    pub fn new(w: f32, h: f32) -> Self {
        Self { w, h, heap: vec![], row: None, wanted: feel::FIRST, poured: 0, since: 0., left_over: 0., still: 0., seed: 0x9e37_79b9 }
    }

    fn chance(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / (1 << 24) as f32
    }

    /// As many as belong to a progress from 0 to 1. None is ever taken away again.
    pub fn fill(&mut self, part: f32) {
        let n = feel::FIRST + ((feel::ALL - feel::FIRST) as f32 * part.clamp(0., 1.)).round() as usize;
        self.wanted = self.wanted.max(n);
    }

    /// All that should be there have been let go and are at rest, or nearly.
    pub fn settled(&self) -> bool {
        self.poured >= self.wanted && self.heap.iter().all(|c| c.landed)
    }

    /// Nothing moves, so nothing has to be drawn again.
    pub fn at_rest(&self) -> bool {
        match &self.row {
            Some((_, t)) => *t >= feel::ROW && self.heap.is_empty(),
            None => self.poured >= self.wanted && self.still > 0.25,
        }
    }

    /// The window was pushed by this much speed: the coins stay behind.
    pub fn push(&mut self, vx: f32, vy: f32) {
        if self.row.is_some() || vx.abs() + vy.abs() < 1. {
            return;
        }
        for c in &mut self.heap {
            c.vx = (c.vx - vx).clamp(-1100., 1100.);
            c.vy = (c.vy - vy).clamp(-1100., 1100.);
        }
        self.still = 0.;
    }

    /// Opens the floor under all but three. The light ones nearest to the middle stay.
    pub fn finish(&mut self) {
        if self.row.is_some() {
            return;
        }
        let (mx, my) = (self.w / 2., self.h / 2.);
        let mut near: Vec<usize> = (0..self.heap.len()).collect();
        near.sort_by(|a, b| {
            let d = |i: &usize| {
                let c = &self.heap[*i];
                (c.x - mx).powi(2) + (c.y - my).powi(2) + if c.tone == Tone::Front { 0. } else { 1e9 }
            };
            d(a).total_cmp(&d(b))
        });
        let mut three: Vec<usize> = near.into_iter().take(3).collect();
        three.sort_unstable_by(|a, b| b.cmp(a));
        let mut picked: Vec<Coin> = three.into_iter().map(|i| self.heap.remove(i)).collect();
        picked.sort_by(|a, b| a.x.total_cmp(&b.x));
        if let Ok(three) = <[Coin; 3]>::try_from(picked) {
            self.row = Some((three, 0.));
            // the heap bursts before it falls
            for c in &mut self.heap {
                let (dx, dy) = (c.x - mx, c.y - self.h);
                let d = dx.hypot(dy).max(1.);
                (c.vx, c.vy) = (feel::BURST * dx / d, feel::BURST * (dy / d - 0.5));
            }
        }
    }

    /// At once where all this would end.
    pub fn skip(&mut self) {
        for _ in 0..400 {
            if self.at_rest() {
                break;
            }
            self.advance(1. / 60.);
        }
    }

    pub fn advance(&mut self, dt: f32) {
        if self.at_rest() {
            return;
        }
        self.left_over += dt.min(0.1);
        while self.left_over >= STEP {
            self.left_over -= STEP;
            self.step();
        }
        if let Some((_, t)) = &mut self.row {
            *t += dt;
            let below = self.h + 2. * feel::SIZES[2];
            self.heap.retain(|c| c.y < below);
        }
        let calm = self.heap.iter().all(|c| c.landed && c.vx.hypot(c.vy) < 32.);
        self.still = if calm { self.still + dt } else { 0. };
    }

    fn pour(&mut self) {
        self.since += STEP;
        if self.poured >= self.wanted || self.since < feel::BETWEEN {
            return;
        }
        self.since = 0.;
        let r = feel::SIZES[(self.chance() * 3.) as usize % 3];
        // spread from the first one on, and more in the middle than at the sides
        let side = 2. * (0.5 + self.poured as f32 * 0.618_034).fract() - 1.;
        let x = self.w * (0.5 + 0.46 * side.signum() * (1. - (1. - side.abs()).sqrt()));
        let tone = if self.chance() < 0.24 { Tone::Behind } else { Tone::Front };
        let (vx, vy) = ((self.chance() - 0.5) * 160., 240. + self.chance() * 160.);
        let (turn, spin) = (self.chance() * 3., 10. + self.chance() * 9.);
        let lean = (self.chance() - 0.5) * 1.6;
        self.heap.push(Coin { x: x.clamp(r, self.w - r), y: -r - 6., from_x: 0., from_y: 0., vx, vy, r, turn, spin, lean, landed: false, tone });
        self.poured += 1;
    }

    /// Places first, speeds from them: whoever pushes two coins apart this way gives them no speed, and a heap of any
    /// height comes to rest.
    fn step(&mut self) {
        let open = self.row.is_some();
        if !open {
            self.pour();
        }
        for c in &mut self.heap {
            c.vy += feel::GRAVITY * STEP;
            (c.from_x, c.from_y) = (c.x, c.y);
            c.x += c.vx * STEP;
            c.y += c.vy * STEP;
            if c.landed {
                // on to the nearest side, a full circle again
                let goal = (c.turn / std::f32::consts::PI).round() * std::f32::consts::PI;
                c.turn += (goal - c.turn) * (1. - (-STEP / 0.035).exp());
            } else {
                c.turn += c.spin * STEP;
            }
        }
        let mut touching: Vec<Touch> = vec![];
        for round in 0..3 {
            for a in 0..self.heap.len() {
                let (front, rest) = self.heap.split_at_mut(a + 1);
                let one = &mut front[a];
                for (i, other) in rest.iter_mut().enumerate() {
                    let Some((nx, ny)) = apart(one, other) else { continue };
                    if round == 0 {
                        let before = (other.vx - one.vx) * nx + (other.vy - one.vy) * ny;
                        touching.push(Touch { a, b: Some(a + 1 + i), nx, ny, before });
                    }
                }
                let r = one.r + feel::GAP / 2.;
                let sides = [(r - one.x, 1., 0.), (one.x + r - self.w, -1., 0.), (if open { 0. } else { one.y + r - self.h }, 0., -1.)];
                for (over, nx, ny) in sides {
                    if over <= 0. {
                        continue;
                    }
                    one.x += nx * over;
                    one.y += ny * over;
                    one.landed |= ny < 0.;
                    if round == 0 {
                        touching.push(Touch { a, b: None, nx, ny, before: one.vx * nx + one.vy * ny });
                    }
                }
            }
        }
        for c in &mut self.heap {
            (c.vx, c.vy) = ((c.x - c.from_x) / STEP, (c.y - c.from_y) / STEP);
            // what is nearly still becomes still
            if c.landed && c.vx.hypot(c.vy) < feel::QUIET {
                (c.vx, c.vy) = (c.vx * (1. - 6. * STEP), c.vy * (1. - 6. * STEP));
            }
        }
        touching.iter().for_each(|t| self.strike(t));
    }

    /// What a contact does to the speeds: some of it comes back, and along the contact it rubs.
    fn strike(&mut self, t: &Touch) {
        let a = &self.heap[t.a];
        let (ma, (bx, by, mb)) = (1. / (a.r * a.r), t.b.map_or((0., 0., 0.), |b| (self.heap[b].vx, self.heap[b].vy, 1. / (self.heap[b].r * self.heap[b].r))));
        // the normal of a side points at the coin, that of two coins at the second one
        let sign = if t.b.is_some() { 1. } else { -1. };
        let (rx, ry) = ((bx - a.vx) * sign, (by - a.vy) * sign);
        let back = if -t.before > feel::QUIET { -feel::BOUNCE * t.before } else { 0. };
        let j = (back - (rx * t.nx + ry * t.ny)) / (ma + mb);
        let along = ry * t.nx - rx * t.ny;
        let most = feel::FRICTION * (back - t.before).max(0.);
        let f = -along.clamp(-most, most) / (ma + mb);
        let (ix, iy) = (t.nx * j - t.ny * f, t.ny * j + t.nx * f);
        let a = &mut self.heap[t.a];
        a.vx -= sign * ix * ma;
        a.vy -= sign * iy * ma;
        if let Some(b) = t.b {
            let b = &mut self.heap[b];
            b.vx += ix * mb;
            b.vy += iy * mb;
        }
    }

    pub fn heap(&self) -> impl Iterator<Item = Disc> + '_ {
        self.heap.iter().map(disc)
    }

    /// The three of the icon from back to front, in the measures of assets/icon.svg: coins of 21 units at 38, 50 and 62,
    /// the two in front each on a disc of 25, one unit to the right.
    pub fn row(&self, unit: f32) -> Option<[Placed; 3]> {
        let (three, t) = self.row.as_ref()?;
        let k = ease(t / feel::ROW);
        let to = |a: f32, b: f32| a + (b - a) * k;
        Some([2usize, 1, 0].map(|i| {
            let c = &three[i];
            let x = self.w / 2. + (i as f32 - 1.) * 12. * unit;
            let coin = Disc { x: to(c.x, x), y: to(c.y, self.h / 2.), r: to(c.r, 21. * unit), ..disc(c) };
            let cut = (i < 2).then(|| (to(c.x, x + unit), to(c.r + feel::GAP / 2., 25. * unit)));
            Placed { coin, cut, dark: k }
        }))
    }
}

fn disc(c: &Coin) -> Disc {
    // the edge of a coin is never nothing
    let open = c.turn.cos().abs().max(0.14);
    Disc { x: c.x, y: c.y, r: c.r, open: if open > 0.995 { 1. } else { open }, lean: c.lean, tone: c.tone }
}

/// Moves two coins that touch apart, the heavy one less than the light one, and says which way the second one lies.
fn apart(a: &mut Coin, b: &mut Coin) -> Option<(f32, f32)> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let near = a.r + b.r + feel::GAP;
    let d2 = dx * dx + dy * dy;
    if d2 >= near * near || d2 < 1e-6 {
        return None;
    }
    let d = d2.sqrt();
    let (nx, ny) = (dx / d, dy / d);
    let (ma, mb) = (1. / (a.r * a.r), 1. / (b.r * b.r));
    let over = (near - d) / (ma + mb);
    a.x -= nx * over * ma;
    a.y -= ny * over * ma;
    b.x += nx * over * mb;
    b.y += ny * over * mb;
    (a.landed, b.landed) = (true, true);
    Some((nx, ny))
}

/// cubic-bezier(0.2, 0.8, 0.2, 1): off at once, and gently into place.
fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    let at = |a: f32, b: f32, s: f32| 3. * a * s * (1. - s).powi(2) + 3. * b * s * s * (1. - s) + s.powi(3);
    let (mut low, mut high) = (0., 1.);
    for _ in 0..24 {
        let mid = (low + high) / 2.;
        if at(0.2, 0.2, mid) < t { low = mid } else { high = mid }
    }
    if t >= 1. { 1. } else { at(0.8, 1., (low + high) / 2.) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f32 = 1. / 60.;

    fn run(c: &mut Coins, seconds: f32) {
        (0..(seconds / FRAME) as usize).for_each(|_| c.advance(FRAME));
    }

    fn poured(part: f32) -> Coins {
        let mut c = Coins::new(680., 290.);
        c.fill(part);
        c.skip();
        c
    }

    #[test]
    fn they_come_to_rest_inside_and_apart() {
        for part in [0., 0.4, 1.] {
            let c = poured(part);
            assert!(c.at_rest(), "{part}");
            let all: Vec<Disc> = c.heap().collect();
            assert_eq!(all.len(), feel::FIRST + ((feel::ALL - feel::FIRST) as f32 * part).round() as usize);
            for (i, a) in all.iter().enumerate() {
                assert!(a.open == 1. && a.x - a.r >= 0. && a.x + a.r <= 680. && a.y + a.r <= 290. && a.y - a.r > 0., "{a:?}");
                assert!(all[i + 1..].iter().all(|b| (a.x - b.x).hypot(a.y - b.y) > a.r + b.r), "{part}: two on top of each other");
            }
        }
    }

    #[test]
    fn the_first_ones_rest_soon() {
        let mut c = Coins::new(680., 290.);
        run(&mut c, 2.2);
        assert!(c.at_rest());
    }

    #[test]
    fn the_end_is_the_icon() {
        let mut c = poured(1.);
        c.finish();
        run(&mut c, 1.5);
        assert!(c.at_rest() && c.heap().count() == 0);
        let unit = 2.5;
        let [back, middle, front] = c.row(unit).expect("row");
        for (p, x) in [(back, 62.), (middle, 50.), (front, 38.)] {
            assert!((p.coin.x - (340. + (x - 50.) * unit)).abs() < 0.01 && (p.coin.y - 145.).abs() < 0.01 && (p.coin.r - 21. * unit).abs() < 0.01);
            assert!(p.coin.tone == Tone::Front && p.coin.open == 1. && p.dark == 1.);
        }
        assert!(back.cut.is_none() && front.cut.is_some_and(|(x, r)| (x - (340. - 11. * unit)).abs() < 0.01 && r == 25. * unit));
    }

    #[test]
    fn a_push_wakes_them_and_loses_none() {
        let mut c = poured(0.5);
        let n = c.heap().count();
        c.push(900., -700.);
        assert!(!c.at_rest());
        run(&mut c, 4.);
        assert!(c.at_rest() && c.heap().count() == n && c.heap().all(|d| d.y > 0. && d.x > 0. && d.x < 680.));
    }
}
