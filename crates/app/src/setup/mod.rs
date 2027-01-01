//! The setup window (`Groschen.exe --setup …`). Groschen-Setup-x.y.z.exe unpacks the app into a temporary folder
//! and runs it in this mode, so the installer looks like the app because it is the app. The installation itself is
//! the installer's own script, started silently from here: see `install`.
//!
//! Without an installer, in debug builds only: `cargo run -p groschen -- --setup` plays an installation, and
//! `GROSCHEN_SETUP_VIEW=ready|update|again|installing|done|failed` stays in that state for pictures.

mod install;

pub use install::{Args, Call, call};

use crate::theme::{self, CONTROL, Look as _, RADIUS, Tokens, Type as _, alpha};
use crate::ui::{Kind, button, checkbox, icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use install::{Existing, Outcome, Progress};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const WIDTH: f32 = 680.;
const HEIGHT: f32 = 500.;
const HERO: f32 = 248.;
const GUTTER: f32 = 40.;
/// The icon's own colours, the same in light and dark.
const GREEN: u32 = 0x1d4b3e;
const CREAM: u32 = 0xf4ebdd;
/// Across a coin, which is 42 of the icon's 100 units.
const COIN: f32 = 96.;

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
    /// `target` eased. Number, bar and coins all show this one.
    shown: f32,
    step: &'static str,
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
        theme::install(Tokens::of(choice, cx.window_appearance()), cx);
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
        let view = cx.new(|cx| Setup::new(args, cx));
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

/// How far the coins have fanned out for a progress. Early, so that the second coin is seen soon, and slower
/// towards the finished row.
fn spread(shown: f32) -> f32 {
    1. - (1. - shown.clamp(0., 1.)).powf(1.5)
}

/// Pixels for one of the icon's units. From one coin to the next are 12 of them, and with quarters of a pixel of
/// the screen that is a whole number at every scaling: all three coins and both gaps come out the same.
fn unit(scale: f32) -> f32 {
    (COIN / 42. * scale * 4.).round() / 4. / scale
}

/// The coin row of the icon in its own measures (assets/icon.svg, 100 units): coins of 21 at 38, 50 and 62, the two
/// in front each on a green disc of 25, one unit to the right, which cuts the gap. At 0 all lie on the middle one and
/// a single coin is seen, at 1 it is the icon.
fn coins(spread: f32, unit: f32) -> Div {
    let (green, cream): (Hsla, Hsla) = (rgb(GREEN).into(), rgb(CREAM).into());
    // the box is the finished row: 17 to 83 wide, 29 to 71 high
    let disc = |x: f32, r: f32, color: Hsla| div().absolute().left(px((x - r - 17.) * unit)).top(px((21. - r) * unit)).size(px(2. * r * unit)).rounded_full().bg(color);
    let gap = 12. * spread;
    div()
        .relative()
        .flex_shrink_0()
        .w(px(66. * unit))
        .h(px(42. * unit))
        .child(disc(50. + gap, 21., cream))
        .child(disc(51., 25., green))
        .child(disc(50., 21., cream))
        .child(disc(51. - gap, 25., green))
        .child(disc(50. - gap, 21., cream))
}

/// Minimise and close like the main window's, in the cream of the coins. This window has no maximise.
fn caption(id: &'static str, glyph: char, area: WindowControlArea) -> Stateful<Div> {
    let cream: Hsla = rgb(CREAM).into();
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
    fn new(args: Args, cx: &mut Context<Self>) -> Self {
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
            Phase::Failed(_) => {
                self.phase = Phase::Ready;
                self.gather(cx);
            }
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

    /// The coins go back onto one stack.
    fn gather(&mut self, cx: &mut Context<Self>) {
        Self::each_frame(cx, |this, dt, cx| {
            if this.phase != Phase::Ready {
                return false;
            }
            this.shown *= (-dt / 0.12).exp();
            if this.shown < 0.004 {
                this.shown = 0.;
            }
            cx.notify();
            this.shown > 0.
        });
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

    fn hero(&self, window: &Window) -> Div {
        let mac = cfg!(target_os = "macos");
        let busy = self.phase == Phase::Installing;
        div()
            .relative()
            .flex()
            .flex_shrink_0()
            .h(px(HERO))
            .items_center()
            .justify_center()
            .bg(rgb(GREEN))
            .window_control_area(WindowControlArea::Drag)
            // a Mac window is moved by the app when it draws the bar itself
            .when(mac, |d| d.on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move()))
            .child(coins(spread(self.shown), unit(window.scale_factor())))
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
            folder.h(px(CONTROL + 6.)).pl(px(10.)).pr(px(3.)).rounded(px(RADIUS)).bg(t.field).child(path).child(
                button("change", Kind::Quiet, cx).track_focus(&self.change).child("Ändern").on_click(cx.listener(|this, _, window, cx| this.pick_dir(window, cx))),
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
            .rounded(px(RADIUS))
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

    fn progress(&self, t: &Tokens) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .h(px(20.))
            .child(div().flex_1().h(px(3.)).rounded(px(2.)).bg(t.line_strong).child(div().h_full().rounded(px(2.)).bg(t.accent).w(relative(self.shown))))
            .child(div().w(px(44.)).flex().justify_end().text_color(t.muted).digits().child(format!("{}\u{a0}%", (self.shown * 100.).round() as u32)))
    }
}

impl Render for Setup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.look().clone();
        let words = self.words();
        let body = match self.phase {
            Phase::Ready => Some(self.options(&t, cx)),
            Phase::Installing => Some(self.progress(&t)),
            Phase::Done | Phase::Failed(_) => None,
        };
        let busy = self.phase == Phase::Installing;
        let over = matches!(self.phase, Phase::Done | Phase::Failed(_));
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
                    .pt(px(28.))
                    .pb(px(24.))
                    .child(div().figure().child(words.title))
                    .when(!words.line.is_empty(), |d| d.child(div().mt(px(4.)).text_color(t.muted).child(words.line)))
                    .children(body.map(|b| b.mt(px(18.))))
                    .child(div().flex_1())
                    .child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .h(px(CONTROL))
                            .items_center()
                            .gap(px(8.))
                            .child(div().flex_1().small().digits().text_color(t.faint).child(self.args.version.clone()))
                            .when(over, |d| d.child(button("close", Kind::Plain, cx).track_focus(&self.close).min_w(px(88.)).child("Schließen").on_click(|_, _, cx| cx.quit())))
                            .when(!busy, |d| {
                                d.child(button("main", Kind::Primary, cx).min_w(px(88.)).px(px(14.)).child(words.main).on_click(cx.listener(|this, e, window, cx| {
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
                let view = cx.new(|cx| Setup::new(args, cx));
                window.focus(&view.read(cx).focus.clone(), cx);
                view
            })
        });
        let (window, view) = opened.await.unwrap();
        let mut act = |cx: &mut TestAppContext, f: &dyn Fn(&mut Window, &mut App)| {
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
    fn the_coins_fan_out_without_turning_back() {
        assert_eq!((spread(0.), spread(1.)), (0., 1.));
        let all: Vec<f32> = (0..=100).map(|i| spread(i as f32 / 100.)).collect();
        assert!(all.windows(2).all(|w| w[0] < w[1] && w[1] <= 1.));
        assert_eq!((spread(-1.), spread(2.)), (0., 1.));
        // from coin to coin a whole number of the screen's pixels, and a coin of about the size it is meant to have
        for scale in [1., 1.25, 1.5, 1.75, 2., 2.25, 3.] {
            let step = 12. * unit(scale) * scale;
            assert!((step - step.round()).abs() < 1e-3 && (42. * unit(scale) - COIN).abs() < 5., "{scale}");
        }
    }
}
