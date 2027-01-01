//! The setup window (`Groschen.exe --setup …`). Groschen-Setup-x.y.z.exe unpacks the app into a temporary folder
//! and runs it in this mode, so the installer looks like the app because it is the app. The installation itself is
//! the installer's own script, started silently from here: see `install`.
//!
//! Without an installer, in debug builds only: `cargo run -p groschen -- --setup` plays an installation, and
//! `GROSCHEN_SETUP_VIEW=ready|update|again|installing|done|failed` stays in that state for pictures.

mod coins;
mod install;

pub use install::{Args, Call, call};

use crate::theme::{self, Look as _, Tokens, Type as _, alpha};
use crate::ui::{Kind, button, checkbox, icon};
use coins::{Coins, Disc, Tone};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use install::{Existing, Outcome, Progress};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const WIDTH: f32 = 680.;
const HEIGHT: f32 = 540.;
const HERO: f32 = 300.;
const GUTTER: f32 = 32.;
/// A coin of the finished row across, which is 42 of the icon's 100 units.
const COIN: f32 = 105.;

/// Colours and shapes of this window, all in one place.
mod look {
    use super::*;

    /// The ground the coins lie on, the same in light and dark.
    pub const GREEN: u32 = 0x1d4b3e;
    pub const LIGHT_GREEN: u32 = 0x3b7a66;
    pub const CREAM: u32 = 0xf4ebdd;
    /// Only where the person has something to do.
    pub const YELLOW: u32 = 0xf7c244;
    pub const ON_YELLOW: u32 = 0x14261f;
    pub const BUTTON: f32 = 40.;
    pub const ROUND: f32 = 10.;
    pub const ROUND_AREA: f32 = 16.;

    pub fn tokens(t: Tokens) -> Tokens {
        let c = |light: u32, dark: u32| -> Hsla { rgb(if t.dark { dark } else { light }).into() };
        let ink = c(0x14261f, 0xeef2ec);
        Tokens {
            canvas: c(0xeef2ed, 0x1b2622),
            surface: c(0xffffff, 0x0f1714),
            raised: c(0xffffff, 0x1b2622),
            ink,
            muted: c(0x55655e, 0x9dada5),
            faint: c(0x55655e, 0x9dada5),
            line_strong: c(0xc9d4cb, 0x3a4a43),
            field: c(0xeef2ed, 0x1b2622),
            field_hover: c(0xdfe8df, 0x27362f),
            accent: c(GREEN, CREAM),
            accent_hover: c(0x2b6152, 0xffffff),
            on_accent: c(CREAM, ON_YELLOW),
            ..t
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Phase {
    Ready,
    Installing,
    Done,
    Failed(String),
}

struct Setup {
    args: Args,
    existing: Option<Existing>,
    dir: PathBuf,
    desktop: bool,
    phase: Phase,
    /// The installer's progress, at most a bar length per second, so that a fast disk does not make it jump.
    target: f32,
    /// `target` eased. Number and coins both show this one.
    shown: f32,
    step: &'static str,
    coins: Coins,
    /// When the coins were last moved on, while they move.
    drawn: Option<Instant>,
    /// No movement, only where it ends.
    calm: bool,
    /// Where the window is, and how fast and when it was last moved: the coins feel it.
    at: Point<Pixels>,
    carried: (f32, f32),
    moved: Instant,
    focus: FocusHandle,
    /// The buttons beside the main one. Enter is theirs while they have the keyboard.
    change: FocusHandle,
    close: FocusHandle,
}

/// The process as the setup window. Nothing of the app itself is started: no running one is looked for, neither
/// preferences nor receipts are read, and nothing is connected.
pub fn run(args: Args) {
    let choice = crate::preview::Preview::from_env().theme.unwrap_or_default();
    gpui_kit::application().with_assets(crate::assets::Assets).run(move |cx| {
        gpui_kit::init(cx);
        theme::install(look::tokens(Tokens::of(choice, cx.window_appearance())), cx);
        open(args, cx);
    });
}

fn open(args: Args, cx: &mut App) {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, size(px(WIDTH), px(HEIGHT)), cx)),
        titlebar: Some(TitlebarOptions { title: Some("Groschen Setup".into()), appears_transparent: true, traffic_light_position: Some(point(px(14.), px(14.))) }),
        is_resizable: false,
        ..Default::default()
    };
    let real = args.installer.is_some();
    let opened = gpui_kit::open_window(options, cx, move |window, cx| {
        let view = cx.new(|cx| Setup::new(args, window, cx));
        let weak = view.downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            let busy = weak.read_with(cx, |s, _| s.phase == Phase::Installing).unwrap_or(false);
            if !busy {
                cx.quit();
            }
            !busy
        });
        window.focus(&view.read(cx).focus.clone(), cx);
        window.activate_window();
        view
    });
    cx.spawn(async move |cx| match opened.await {
        Ok(_) if real => install::mark_opened(),
        Ok(_) => {}
        // the installer finds no mark and goes on with its own page
        Err(_) => cx.update(|cx| cx.quit()),
    })
    .detach();
}

/// The version one below, for looking at an update.
fn older(version: &str) -> String {
    match numbers(version).as_deref() {
        Some([a, b, c]) if *c > 0 => format!("{a}.{b}.{}", c - 1),
        Some([a, b, _]) if *b > 0 => format!("{a}.{}.9", b - 1),
        _ => "0.0.1".into(),
    }
}

fn numbers(version: &str) -> Option<Vec<u32>> {
    version.trim_start_matches('v').split('.').map(|p| p.parse().ok()).collect()
}

/// Heading, the line below it and the main button.
#[derive(Debug, PartialEq)]
struct Words {
    title: &'static str,
    line: String,
    main: &'static str,
}

/// `installed`: the version that is there, unknown if the inner one is missing.
fn words(phase: &Phase, installed: Option<Option<&str>>, new: &str, step: &str) -> Words {
    let w = |title, line: &str, main| Words { title, line: line.into(), main };
    match (phase, installed) {
        (Phase::Ready, None) => w("Groschen installieren", "", "Installieren"),
        (Phase::Ready, Some(Some(old))) if old == new => w("Groschen neu installieren", "", "Neu installieren"),
        // going back is no update, and is not called one
        (Phase::Ready, Some(Some(old))) if numbers(old).zip(numbers(new)).is_some_and(|(o, n)| o > n) => w("Groschen installieren", &format!("Von {old} auf {new}"), "Installieren"),
        (Phase::Ready, Some(old)) => w("Groschen aktualisieren", &old.map(|old| format!("Von {old} auf {new}")).unwrap_or_default(), "Aktualisieren"),
        (Phase::Installing, _) => w("Wird installiert", step, ""),
        (Phase::Done, _) => w("Groschen ist bereit", "", "Öffnen"),
        (Phase::Failed(why), _) => w("Das hat nicht geklappt", why, "Zurück"),
    }
}

/// A path that is too long loses its middle: where it starts and where it ends say the most.
fn shorten(path: &str, most: usize) -> String {
    let count = |s: &str| s.chars().count();
    if count(path) <= most {
        return path.into();
    }
    let sep = if path.contains('\\') { '\\' } else { '/' };
    let parts: Vec<&str> = path.split(sep).collect();
    let mut tail = String::new();
    for p in parts.iter().skip(1).rev() {
        if count(parts[0]) + 2 + count(p) + 1 + count(&tail) > most {
            break;
        }
        tail = format!("{sep}{p}{tail}");
    }
    if tail.is_empty() {
        // one single long name
        let end: String = path.chars().skip(count(path) + 1 - most).collect();
        return format!("…{end}");
    }
    format!("{}{sep}…{tail}", parts[0])
}

/// Pixels for one of the icon's units. From one coin to the next are 12 of them, and with quarters of a pixel of
/// the screen that is a whole number at every scaling: all three coins and both gaps come out the same.
fn unit(scale: f32) -> f32 {
    (COIN / 42. * scale * 4.).round() / 4. / scale
}

fn paint(d: &Disc, color: Hsla, origin: Point<Pixels>, window: &mut Window) {
    let middle = origin + point(px(d.x), px(d.y));
    if d.open == 1. {
        let r = px(d.r);
        window.paint_quad(fill(Bounds::new(middle - point(r, r), size(r * 2., r * 2.)), color).corner_radii(r));
        return;
    }
    // turning over in the air: as wide as ever, but less high
    let (cos, sin) = (d.lean.cos() * d.r, d.lean.sin() * d.r);
    let (left, right) = (middle - point(px(cos), px(sin)), middle + point(px(cos), px(sin)));
    let radii = point(px(d.r), px(d.r * d.open));
    let mut path = PathBuilder::fill();
    path.move_to(left);
    path.arc_to(radii, px(d.lean.to_degrees()), false, true, right);
    path.arc_to(radii, px(d.lean.to_degrees()), false, true, left);
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// Minimise and close like the main window's, in the cream of the coins. This window has no maximise.
fn caption(id: &'static str, glyph: char, area: WindowControlArea) -> Stateful<Div> {
    let cream: Hsla = rgb(look::CREAM).into();
    let close = area == WindowControlArea::Close;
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
        .text_color(cream)
        .window_control_area(area)
        .map(|d| if close { d.hover(|s| s.bg(rgb(0xc42b1c)).text_color(white())) } else { d.hover(move |s| s.bg(alpha(cream, 0.12))) })
        .child(glyph.to_string())
}

/// Enter on a button that has the keyboard. The main one leaves it to the window, which presses it wherever the
/// keyboard is.
fn by_enter(e: &ClickEvent) -> bool {
    matches!(e, ClickEvent::Keyboard(k) if k.button == KeyboardButton::Enter)
}

impl Setup {
    fn new(args: Args, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // only without an installer, so that a picture never installs anything
        let view = if args.installer.is_none() { std::env::var("GROSCHEN_SETUP_VIEW").unwrap_or_default() } else { String::new() };
        let existing = match view.as_str() {
            "update" => Some(Existing { dir: args.dir.clone(), version: Some(older(&args.version)) }),
            "again" => Some(Existing { dir: args.dir.clone(), version: Some(args.version.clone()) }),
            _ if args.installer.is_none() => None,
            _ => install::existing(),
        };
        let (phase, shown, step) = match view.as_str() {
            "installing" => (Phase::Installing, 0.58, "Dateien kopieren"),
            "done" => (Phase::Done, 1., ""),
            // where the installer gives up when the app does not end
            "failed" => (Phase::Failed(install::sample_failure()), 0.04, ""),
            _ => (Phase::Ready, 0., ""),
        };
        let calm = install::calm();
        let mut coins = Coins::new(WIDTH, HERO);
        coins.fill(shown);
        if calm || phase != Phase::Ready {
            coins.skip();
        }
        if phase == Phase::Done {
            coins.finish();
            coins.skip();
        }
        cx.observe_window_bounds(window, Self::carry).detach();
        Self {
            dir: existing.as_ref().map_or_else(|| args.dir.clone(), |e| e.dir.clone()),
            // an update leaves the desktop as the person has it
            desktop: existing.is_none() || install::has_desktop_shortcut(),
            existing,
            args,
            phase,
            target: shown,
            shown,
            step,
            coins,
            drawn: None,
            calm,
            at: window.bounds().origin,
            carried: (0., 0.),
            moved: Instant::now(),
            focus: cx.focus_handle(),
            change: cx.focus_handle().tab_index(0).tab_stop(true),
            close: cx.focus_handle().tab_index(0).tab_stop(true),
        }
    }

    fn words(&self) -> Words {
        words(&self.phase, self.existing.as_ref().map(|e| e.version.as_deref()), &self.args.version, self.step)
    }

    /// The main button.
    fn go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.phase {
            Phase::Ready => self.install(cx),
            // back to the choices: the folder may be what went wrong
            Phase::Failed(_) => self.phase = Phase::Ready,
            Phase::Done => self.launch(cx),
            Phase::Installing => {}
        }
        // what had the keyboard may be gone now
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Calls `f` with the seconds since the last time, until it says no.
    fn each_frame(cx: &mut Context<Self>, mut f: impl FnMut(&mut Self, f32, &mut Context<Self>) -> bool + 'static) {
        cx.spawn(async move |this, cx| {
            let mut last = Instant::now();
            loop {
                cx.background_executor().timer(Duration::from_millis(16)).await;
                // a window that was held does not leap afterwards
                let dt = std::mem::replace(&mut last, Instant::now()).elapsed().as_secs_f32().min(0.1);
                if !this.update(cx, |this, cx| f(this, dt, cx)).unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }

    fn install(&mut self, cx: &mut Context<Self>) {
        let state = install::start(&self.args, self.dir.clone(), self.desktop);
        self.phase = Phase::Installing;
        (self.target, self.shown) = (0., 0.);
        self.step = install::preparing();
        Self::each_frame(cx, move |this, dt, cx| this.follow(&state, dt, cx));
    }

    /// Takes over the installer's progress; false once it is over. It is done when the bar has arrived.
    fn follow(&mut self, state: &Mutex<Progress>, dt: f32, cx: &mut Context<Self>) -> bool {
        let Ok(p) = state.lock().map(|p| p.clone()) else { return false };
        self.step = p.step;
        self.target = p.part.min(self.target + dt);
        self.shown += (self.target - self.shown) * (1. - (-dt / 0.22).exp());
        if self.target - self.shown < 0.004 {
            self.shown = self.target;
        }
        self.phase = match p.outcome {
            // the coins stay where they are
            Outcome::Failed(why) => Phase::Failed(why),
            Outcome::Done if self.shown >= 1. => Phase::Done,
            _ => Phase::Installing,
        };
        cx.notify();
        self.phase == Phase::Installing
    }

    /// The window was moved: the coins stay behind, and run on when it stops.
    fn carry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (to, now) = (window.bounds().origin, Instant::now());
        let by = to - std::mem::replace(&mut self.at, to);
        let dt = (now - std::mem::replace(&mut self.moved, now)).as_secs_f32().clamp(0.008, 0.1);
        if self.calm {
            return;
        }
        let speed = (f32::from(by.x) / dt, f32::from(by.y) / dt);
        let speed = (speed.0.clamp(-2500., 2500.), speed.1.clamp(-2500., 2500.));
        // not the whole of it, or a quick move empties the window
        self.coins.push((speed.0 - self.carried.0) * 0.3, (speed.1 - self.carried.1) * 0.3);
        self.carried = speed;
        cx.notify();
    }

    /// Moves the coins on by the time since the last frame, and asks for the next one as long as they move.
    fn roll(&mut self, window: &Window) {
        let now = Instant::now();
        if self.carried != (0., 0.) && self.moved.elapsed() > Duration::from_millis(50) {
            let (x, y) = std::mem::take(&mut self.carried);
            self.coins.push(-x * 0.3, -y * 0.3);
        }
        self.coins.fill(self.shown);
        if self.calm {
            self.coins.skip();
        }
        if self.phase == Phase::Done && self.coins.settled() {
            self.coins.finish();
            if self.calm {
                self.coins.skip();
            }
        }
        if self.coins.at_rest() && self.carried == (0., 0.) {
            self.drawn = None;
            return;
        }
        let dt = self.drawn.replace(now).map_or(1. / 60., |last| (now - last).as_secs_f32());
        self.coins.advance(dt);
        window.request_animation_frame();
    }

    fn launch(&mut self, cx: &mut Context<Self>) {
        if self.args.installer.is_none() {
            return cx.quit();
        }
        match install::launch(&self.dir) {
            Ok(()) => cx.quit(),
            Err(why) => self.phase = Phase::Failed(why),
        }
    }

    fn pick_dir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Auswählen".into()) });
        cx.spawn_in(window, async move |this, cx| {
            let picked = asked.await.ok().and_then(Result::ok).flatten().and_then(|p| p.into_iter().next());
            this.update_in(cx, |this, window, cx| {
                if let Some(p) = picked {
                    this.dir = install::app_folder(&p);
                }
                // Enter is the main button again, not this one a second time
                window.focus(&this.focus, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn coins(&self, unit: f32) -> impl IntoElement {
        let (green, cream, light): (Hsla, Hsla, Hsla) = (rgb(look::GREEN).into(), rgb(look::CREAM).into(), rgb(look::LIGHT_GREEN).into());
        let color = move |d: &Disc| if d.tone == Tone::Cream { cream } else { light };
        let (heap, row): (Vec<Disc>, _) = (self.coins.heap().collect(), self.coins.row(unit));
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                heap.iter().for_each(|d| paint(d, color(d), bounds.origin, window));
                for p in row.iter().flatten() {
                    if let Some((x, r)) = p.cut {
                        paint(&Disc { x, r, open: 1., ..p.coin }, green, bounds.origin, window);
                    }
                    paint(&p.coin, color(&p.coin), bounds.origin, window);
                }
            },
        )
        .absolute()
        .inset_0()
    }

    fn hero(&self, window: &Window) -> Div {
        let mac = cfg!(target_os = "macos");
        let busy = self.phase == Phase::Installing;
        div()
            .relative()
            .flex()
            .flex_shrink_0()
            .h(px(HERO))
            .bg(rgb(look::GREEN))
            .overflow_hidden()
            .window_control_area(WindowControlArea::Drag)
            // a Mac window is moved by the app when it draws the bar itself
            .when(mac, |d| d.on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move()))
            .child(self.coins(unit(window.scale_factor())))
            .when(!mac, |d| {
                d.child(
                    div()
                        .absolute()
                        .top_0()
                        .right_0()
                        .flex()
                        .h(px(32.))
                        .child(caption("minimize", '\u{E921}', WindowControlArea::Min))
                        // an installation is not left halfway
                        .when(!busy, |d| d.child(caption("close-window", '\u{E8BB}', WindowControlArea::Close))),
                )
            })
    }

    fn options(&self, t: &Tokens, cx: &mut Context<Self>) -> Div {
        let fixed = self.existing.is_some();
        let path = div().flex_1().min_w_0().truncate().child(shorten(&self.dir.display().to_string(), 58));
        let folder = div().flex().items_center().gap(px(8.)).child(icon("folder-simple").text_color(t.muted));
        let folder = if fixed {
            // what is there stays where it is, and does not look as if it could be moved
            folder.h(px(20.)).child(path.text_color(t.muted))
        } else {
            folder.h(px(look::BUTTON)).pl(px(12.)).pr(px(4.)).rounded(px(look::ROUND)).bg(t.field).child(path).child(
                button("change", Kind::Quiet, cx).h(px(32.)).rounded(px(look::ROUND - 3.)).track_focus(&self.change).child("Ändern").on_click(cx.listener(|this, _, window, cx| this.pick_dir(window, cx))),
            )
        };
        let tick = div()
            .id("desktop")
            .flex()
            .h(px(22.))
            .ml(px(-4.))
            .px(px(3.))
            .gap(px(8.))
            .items_center()
            .rounded(px(6.))
            .border_1()
            .border_color(transparent_black())
            .cursor_pointer()
            .tab_index(0)
            .focus_visible(|s| s.border_color(t.accent))
            .child(checkbox(self.desktop, cx))
            .child("Verknüpfung auf dem Desktop")
            .on_click(cx.listener(|this, e, _, cx| {
                if !by_enter(e) {
                    this.desktop = !this.desktop;
                    cx.notify();
                }
            }));
        div().flex().flex_col().gap(px(12.)).child(folder).child(div().flex().child(tick))
    }
}

impl Render for Setup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.roll(window);
        let t = cx.look().clone();
        let words = self.words();
        let busy = self.phase == Phase::Installing;
        let over = matches!(self.phase, Phase::Done | Phase::Failed(_));
        let asked = matches!(self.phase, Phase::Failed(_)) || (busy && self.step == install::PLEASE_CLOSE);
        let head = div()
            .child(div().figure().child(words.title))
            .when(!words.line.is_empty(), |d| d.child(div().mt(px(2.)).when(!asked, |d| d.text_color(t.muted)).child(words.line)))
            .when(asked, |d| d.mx(px(-16.)).px(px(16.)).py(px(12.)).rounded(px(look::ROUND_AREA)).bg(rgb(look::YELLOW)).text_color(rgb(look::ON_YELLOW)));
        div()
            .id("setup")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| match e.keystroke.key.as_str() {
                // the buttons beside the main one press themselves
                "enter" if !this.change.is_focused(window) && !this.close.is_focused(window) => this.go(window, cx),
                "escape" if this.phase != Phase::Installing => cx.quit(),
                _ => {}
            }))
            .flex()
            .flex_col()
            .size_full()
            .bg(t.surface)
            .text_color(t.ink)
            .font_family(theme::FONT)
            .body()
            .child(self.hero(window))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .px(px(GUTTER))
                    .pt(px(if asked { 16. } else { 24. }))
                    .pb(px(24.))
                    .child(head)
                    .when(busy, |d| {
                        let percent = format!("{}\u{a0}%", (self.shown * 100.).round() as u32);
                        d.child(div().mt(px(14.)).text_size(px(56.)).line_height(px(60.)).font_weight(FontWeight::EXTRA_BOLD).digits().child(percent))
                    })
                    .when(self.phase == Phase::Ready, |d| d.child(self.options(&t, cx).mt(px(14.))))
                    .child(div().flex_1())
                    .child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .h(px(look::BUTTON))
                            .items_center()
                            .gap(px(8.))
                            .child(div().flex_1().small().digits().text_color(t.faint).child(self.args.version.clone()))
                            .when(over, |d| d.child(button("close", Kind::Plain, cx).h(px(look::BUTTON)).rounded(px(look::ROUND)).px(px(18.)).track_focus(&self.close).child("Schließen").on_click(|_, _, cx| cx.quit())))
                            .when(!busy, |d| {
                                d.child(button("main", Kind::Primary, cx).h(px(look::BUTTON)).rounded(px(look::ROUND)).px(px(22.)).child(words.main).on_click(cx.listener(|this, e, window, cx| {
                                    if !by_enter(e) {
                                        this.go(window, cx);
                                    }
                                })))
                            }),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // the kit's own `test` comes in with everything else and would be expanded into itself
    use ::core::prelude::v1::test;
    use gpui_kit::test::TestWindowExt as _;

    /// The keyboard as a person uses it, with an installation that is only played.
    #[gpui_kit::test]
    async fn enter_is_the_main_button_wherever_the_keyboard_is(cx: &mut TestAppContext) {
        let args = Args { installer: None, dir: "Groschen".into(), version: "0.2.0".into() };
        let opened = cx.update(|cx| {
            gpui_kit::init(cx);
            theme::install(Tokens::light(), cx);
            gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
                let view = cx.new(|cx| Setup::new(args, window, cx));
                window.focus(&view.read(cx).focus.clone(), cx);
                view
            })
        });
        let (window, view) = opened.await.unwrap();
        let act = |cx: &mut TestAppContext, f: &dyn Fn(&mut Window, &mut App)| {
            cx.update_window(window, |_, w, cx| f(w, cx)).unwrap();
            cx.run_until_parked();
            cx.update_window(window, |_, w, cx| w.render_frame(cx)).unwrap();
            cx.update(|cx| (view.read(cx).phase.clone(), view.read(cx).desktop))
        };
        assert_eq!(act(cx, &|_, _| {}), (Phase::Ready, true));
        // past "Ändern" to the tick, which Space takes off
        act(cx, &|w, cx| w.press("tab", cx));
        act(cx, &|w, cx| w.press("tab", cx));
        assert_eq!(act(cx, &|w, cx| w.press("space", cx)), (Phase::Ready, false));
        // the tick has the keyboard, and is not what Enter means
        assert_eq!(act(cx, &|w, cx| w.press("enter", cx)), (Phase::Installing, false));
        // an installation is not left halfway, and not started twice
        assert_eq!(act(cx, &|w, cx| w.press("escape", cx)).0, Phase::Installing);
        assert_eq!(act(cx, &|w, cx| w.press("enter", cx)).0, Phase::Installing);
    }

    #[test]
    fn what_is_there_decides_what_it_is_called() {
        let ready = |installed| words(&Phase::Ready, installed, "0.2.0", "");
        assert_eq!(ready(None), Words { title: "Groschen installieren", line: String::new(), main: "Installieren" });
        assert_eq!(ready(Some(Some("0.1.14"))), Words { title: "Groschen aktualisieren", line: "Von 0.1.14 auf 0.2.0".into(), main: "Aktualisieren" });
        // 0.1.14 is older than 0.1.9 only as a text
        assert_eq!(words(&Phase::Ready, Some(Some("0.1.9")), "0.1.14", "").main, "Aktualisieren");
        assert_eq!(ready(Some(Some("0.2.0"))), Words { title: "Groschen neu installieren", line: String::new(), main: "Neu installieren" });
        // an installation that does not say which one it is
        assert_eq!(ready(Some(None)), Words { title: "Groschen aktualisieren", line: String::new(), main: "Aktualisieren" });
        assert_eq!(ready(Some(Some("0.3.1"))), Words { title: "Groschen installieren", line: "Von 0.3.1 auf 0.2.0".into(), main: "Installieren" });
        assert_eq!(older("0.1.15"), "0.1.14");
        assert_eq!(older("0.2.0"), "0.1.9");
    }

    #[test]
    fn a_long_folder_keeps_both_ends() {
        let short = r"C:\Users\Muster\AppData\Local\Programs\Groschen";
        assert_eq!(shorten(short, 58), short);
        let long = r"C:\Users\vorname.nachname\Eigene Dateien\Programme und Werkzeuge\Buchhaltung\Groschen";
        let cut = shorten(long, 58);
        assert_eq!(cut, r"C:\…\Programme und Werkzeuge\Buchhaltung\Groschen");
        assert!(cut.chars().count() <= 58);
        assert_eq!(shorten("/Users/muster/Library/Application Support/Programs/Groschen", 30), "/…/Programs/Groschen");
        assert_eq!(shorten(&"x".repeat(80), 20).chars().count(), 20);
    }

    #[test]
    fn the_row_falls_on_whole_pixels() {
        for scale in [1., 1.25, 1.5, 1.75, 2., 2.25, 3.] {
            let step = 12. * unit(scale) * scale;
            assert!((step - step.round()).abs() < 1e-3 && (42. * unit(scale) - COIN).abs() < 6., "{scale}");
        }
    }
}
