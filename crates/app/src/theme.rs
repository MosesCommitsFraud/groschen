//! The look: colours, type and measures. Everything drawn takes them from here.

use gpui_kit::*;

/// Font size of the window; all type is given in `rem` of it.
pub const REM: f32 = 14.;
/// What stands above and below an open receipt, a trip, a person, so that their hairlines meet.
pub const BAR: f32 = 48.;
/// The strip above the page, by which the window is moved.
pub const TITLE_BAR: f32 = 48.;
/// The heading of a page, without a line below it.
pub const HEAD: f32 = 64.;
/// Every button, field and select.
pub const CONTROL: f32 = 28.;
/// The bar on the left, and what is left of it when it is folded.
pub const SIDE: f32 = 228.;
pub const RAIL: f32 = 48.;
/// Distance of everything from the edge of its pane.
pub const EDGE: f32 = 24.;
pub const RADIUS: f32 = 6.;
/// Cards, tables, menus and dialogs.
pub const PANEL: f32 = 8.;

#[derive(Clone, Debug)]
pub struct Tokens {
    pub dark: bool,
    /// The ground of every page; nothing but hairlines divides it.
    pub surface: Hsla,
    /// The bar on the left.
    pub side: Hsla,
    /// Groups of values on a page, tables.
    pub card: Hsla,
    /// Menus, dialogs, everything that floats.
    pub raised: Hsla,
    /// What lies around a receipt.
    pub paper: Hsla,
    /// Above a table, below the names of its columns.
    pub head: Hsla,
    pub ink: Hsla,
    /// Values beside what matters most.
    pub mid: Hsla,
    pub muted: Hsla,
    pub faint: Hsla,
    pub line: Hsla,
    pub line_strong: Hsla,
    pub hover: Hsla,
    pub selected: Hsla,
    /// Over a page while a sheet or a dialog is open.
    pub dim: Hsla,
    /// Green as text and as a line.
    pub accent: Hsla,
    pub on_accent: Hsla,
    /// Green as a surface.
    pub primary: Hsla,
    pub primary_hover: Hsla,
    pub primary_line: Hsla,
    pub on_primary: Hsla,
    pub good_line: Hsla,
    pub good_soft: Hsla,
    pub warn: Hsla,
    pub warn_line: Hsla,
    pub warn_soft: Hsla,
    pub danger: Hsla,
    pub shadow: Hsla,
}

impl Global for Tokens {}

fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

pub fn alpha(c: Hsla, a: f32) -> Hsla {
    Hsla { a: c.a * a, ..c }
}

impl Tokens {
    /// Greys with a breath of green. Mint is the colour of the app, amber means that somebody has to do something;
    /// there is no third one.
    pub fn light() -> Self {
        Self {
            dark: false,
            surface: c(0xfdfdfd),
            side: c(0xf7f8f7),
            card: c(0xffffff),
            raised: c(0xffffff),
            paper: c(0xf5f6f6),
            head: c(0xf9faf9),
            ink: c(0x0f1110),
            mid: c(0x464947),
            muted: c(0x676a68),
            faint: c(0x8b908d),
            line: hsla(0., 0., 0., 0.082),
            line_strong: hsla(0., 0., 0., 0.145),
            hover: hsla(0., 0., 0., 0.032),
            selected: hsla(0., 0., 0., 0.055),
            dim: alpha(c(0xeceeed), 0.72),
            accent: c(0x006d41),
            on_accent: c(0xffffff),
            primary: c(0x8ce8b4),
            primary_hover: c(0x72dea4),
            primary_line: c(0x42b079),
            on_primary: c(0x10211a),
            good_line: c(0x7cd3a3),
            good_soft: c(0xe9fbef),
            warn: c(0x8f520d),
            warn_line: c(0xebbf80),
            warn_soft: c(0xfff9ee),
            danger: c(0xab2f27),
            shadow: hsla(0., 0., 0., 0.14),
        }
    }

    pub fn dark() -> Self {
        Self {
            dark: true,
            surface: c(0x131413),
            side: c(0x0f100f),
            card: c(0x181a19),
            raised: c(0x1b1d1c),
            paper: c(0x0d0f0e),
            head: c(0x1b1d1c),
            ink: c(0xedefee),
            mid: c(0xbcbebd),
            muted: c(0x989a99),
            faint: c(0x757877),
            line: alpha(c(0xf2f2f2), 0.075),
            line_strong: alpha(c(0xf2f2f2), 0.133),
            hover: alpha(c(0xffffff), 0.04),
            selected: alpha(c(0xffffff), 0.067),
            dim: alpha(c(0x0c0d0c), 0.69),
            accent: c(0x57da98),
            on_accent: c(0x0b1a15),
            primary: c(0x00633c),
            primary_hover: c(0x077347),
            primary_line: c(0x299663),
            on_primary: c(0xf3f8f5),
            good_line: c(0x1e5a3c),
            good_soft: c(0x16271d),
            warn: c(0xf0ba5f),
            warn_line: c(0x6f4e21),
            warn_soft: c(0x251c12),
            danger: c(0xee8c7c),
            shadow: hsla(0., 0., 0., 0.5),
        }
    }

    pub fn of(choice: Choice, system: WindowAppearance) -> Self {
        let dark = match choice {
            Choice::Light => false,
            Choice::Dark => true,
            Choice::System => matches!(system, WindowAppearance::Dark | WindowAppearance::VibrantDark),
        };
        if dark { Self::dark() } else { Self::light() }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Choice {
    #[default]
    System,
    Light,
    Dark,
}

struct Letters(f32);
impl Global for Letters {}

/// How large everything is written, from the next [`install`] on.
pub fn set_letters(size: f32, cx: &mut App) {
    cx.set_global(Letters(size));
}

/// A size of type that grows with the others.
pub fn pt(size: f32) -> Rems {
    rems(size / REM)
}

/// Sets the colours, also for the kit, whose text fields draw with its own theme.
pub fn install(t: Tokens, cx: &mut App) {
    use component::{Theme, ThemeMode};
    let size = cx.try_global::<Letters>().map_or(REM, |l| l.0);
    let kit = Theme::global_mut(cx);
    kit.mode = if t.dark { ThemeMode::Dark } else { ThemeMode::Light };
    kit.font_size = px(size);
    kit.font_family = FONT.into();
    kit.radius = px(RADIUS);
    kit.foreground = t.ink;
    kit.muted_foreground = t.muted;
    kit.background = t.surface;
    kit.border = t.line;
    kit.input = t.line;
    kit.ring = t.accent;
    kit.caret = t.accent;
    kit.selection = alpha(t.accent, if t.dark { 0.35 } else { 0.2 });
    kit.popover = t.raised;
    kit.popover_foreground = t.ink;
    kit.accent = t.hover;
    kit.accent_foreground = t.ink;
    kit.muted = t.hover;
    kit.primary = t.primary;
    kit.primary_foreground = t.on_primary;
    kit.scrollbar_thumb = alpha(t.ink, 0.2);
    kit.scrollbar_thumb_hover = alpha(t.ink, 0.35);
    cx.set_global(t);
}

pub const FONT: &str = "Familjen Grotesk";
/// Names of columns and figures, keys: short words in capitals that are looked up, not read.
pub const MONO: &str = "Geist Mono";

/// Fixed weights: a variable font is not drawn the same way everywhere.
pub fn load_fonts(cx: &App) {
    let fonts: [&[u8]; 4] = [include_bytes!("../assets/fonts/FamiljenGrotesk-Regular.ttf"), include_bytes!("../assets/fonts/FamiljenGrotesk-Medium.ttf"), include_bytes!("../assets/fonts/FamiljenGrotesk-SemiBold.ttf"), include_bytes!("../assets/fonts/GeistMono-Medium.ttf")];
    // without them the system's own face is drawn
    if let Err(e) = cx.text_system().add_fonts(fonts.map(std::borrow::Cow::Borrowed).into()) {
        eprintln!("fonts: {e}");
    }
}

/// Sets off fast and comes to rest softly, for everything that slides.
pub fn glide(t: f32) -> f32 {
    1. - (1. - t).powi(4)
}

pub trait Look {
    fn look(&self) -> &Tokens;
}

impl Look for App {
    fn look(&self) -> &Tokens {
        self.global::<Tokens>()
    }
}

/// Six sizes, no more.
pub trait Type: Styled + Sized {
    /// The name of a column or of a figure. Written in capitals by [`crate::ui::meta`].
    fn meta(self) -> Self {
        self.font_family(MONO).text_size(rems(11. / REM)).line_height(rems(16. / REM)).strong()
    }
    /// Labels, second lines, hints.
    fn small(self) -> Self {
        self.text_size(rems(12.5 / REM)).line_height(rems(17. / REM))
    }
    fn body(self) -> Self {
        self.text_size(rems(1.)).line_height(rems(20. / REM))
    }
    fn title(self) -> Self {
        self.text_size(rems(15.5 / REM)).line_height(rems(22. / REM)).strong()
    }
    /// The name of a page.
    fn headline(self) -> Self {
        self.text_size(rems(22. / REM)).line_height(rems(28. / REM)).strong()
    }
    /// The amount of a receipt.
    fn figure(self) -> Self {
        self.text_size(rems(26. / REM)).line_height(rems(36. / REM)).strong()
    }
    fn strong(self) -> Self {
        self.font_weight(FontWeight::MEDIUM)
    }
    /// Digits of the same width, for everything that stands in a column.
    fn digits(mut self) -> Self {
        self.text_style().font_features = Some(tabular());
        self
    }
}

impl<T: Styled + Sized> Type for T {}

pub fn tabular() -> FontFeatures {
    static F: std::sync::LazyLock<FontFeatures> = std::sync::LazyLock::new(|| FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])));
    F.clone()
}
