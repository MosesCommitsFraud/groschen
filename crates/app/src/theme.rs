//! The look: colours, type and measures. Everything drawn takes them from here.

use gpui_kit::*;

/// Font size of the window; all type is given in `rem` of it.
pub const REM: f32 = 13.;
/// Bars at the top and bottom of every pane, so that their hairlines meet.
pub const BAR: f32 = 44.;
pub const TITLE_BAR: f32 = 44.;
/// Every button, field and select.
pub const CONTROL: f32 = 28.;
/// The bar with the pages on the left.
pub const SIDE: f32 = 220.;
/// The three buttons of a window, which Windows wants drawn by the app.
pub const CAPTION: f32 = if cfg!(target_os = "macos") { 0. } else { 138. };
/// Distance of everything from the edge of its pane.
pub const EDGE: f32 = 16.;
pub const RADIUS: f32 = 6.;

#[derive(Clone, Debug)]
pub struct Tokens {
    pub dark: bool,
    /// Title bar and what lies around a receipt.
    pub canvas: Hsla,
    /// List and fields.
    pub surface: Hsla,
    /// Menus, dialogs, everything that floats.
    pub raised: Hsla,
    pub ink: Hsla,
    pub muted: Hsla,
    pub faint: Hsla,
    pub line: Hsla,
    pub line_strong: Hsla,
    /// Behind everything that can be changed.
    pub field: Hsla,
    pub field_hover: Hsla,
    pub hover: Hsla,
    pub selected: Hsla,
    pub accent: Hsla,
    pub accent_hover: Hsla,
    pub on_accent: Hsla,
    pub warn: Hsla,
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
    /// Neutral greys; the green of the coin is the only colour, and it is used sparingly.
    pub fn light() -> Self {
        Self {
            dark: false,
            canvas: c(0xf5f5f6),
            surface: c(0xffffff),
            raised: c(0xffffff),
            ink: c(0x1b1c1e),
            muted: c(0x63666d),
            faint: c(0x8d9097),
            line: c(0xeaeaec),
            line_strong: c(0xd9d9dd),
            field: alpha(c(0x1b1c1e), 0.045),
            field_hover: alpha(c(0x1b1c1e), 0.075),
            hover: alpha(c(0x1b1c1e), 0.035),
            selected: c(0xe8efec),
            accent: c(0x1d4b3e),
            accent_hover: c(0x27604f),
            on_accent: c(0xffffff),
            warn: c(0x8f5a0c),
            warn_soft: c(0xfbf0d8),
            danger: c(0xb3261e),
            shadow: hsla(0., 0., 0., 0.14),
        }
    }

    pub fn dark() -> Self {
        Self {
            dark: true,
            canvas: c(0x101112),
            surface: c(0x161718),
            raised: c(0x1e1f21),
            ink: c(0xe7e7e8),
            muted: c(0x9c9ea4),
            faint: c(0x6f7177),
            line: c(0x242527),
            line_strong: c(0x36383c),
            field: alpha(c(0xffffff), 0.05),
            field_hover: alpha(c(0xffffff), 0.085),
            hover: alpha(c(0xffffff), 0.035),
            selected: c(0x1c2b25),
            accent: c(0x7fc4ad),
            accent_hover: c(0x97d2be),
            on_accent: c(0x0b1a15),
            warn: c(0xe2b05c),
            warn_soft: c(0x2e2616),
            danger: c(0xee8c7c),
            shadow: hsla(0., 0., 0., 0.55),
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

/// Sets the colours, also for the kit, whose text fields draw with its own theme.
pub fn install(t: Tokens, cx: &mut App) {
    use component::{Theme, ThemeMode};
    let kit = Theme::global_mut(cx);
    kit.mode = if t.dark { ThemeMode::Dark } else { ThemeMode::Light };
    kit.font_size = px(REM);
    kit.font_family = FONT.into();
    kit.radius = px(RADIUS);
    kit.foreground = t.ink;
    kit.muted_foreground = t.faint;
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
    kit.muted = t.field;
    kit.primary = t.accent;
    kit.primary_foreground = t.on_accent;
    kit.scrollbar_thumb = alpha(t.ink, 0.2);
    kit.scrollbar_thumb_hover = alpha(t.ink, 0.35);
    cx.set_global(t);
}

/// The system's own face.
#[cfg(windows)]
pub const FONT: &str = "Segoe UI Variable Text";
#[cfg(not(windows))]
pub const FONT: &str = ".SystemUIFont";

pub trait Look {
    fn look(&self) -> &Tokens;
}

impl Look for App {
    fn look(&self) -> &Tokens {
        self.global::<Tokens>()
    }
}

/// Four sizes, no more.
pub trait Type: Styled + Sized {
    /// Labels, second lines, hints.
    fn small(self) -> Self {
        self.text_size(rems(12. / REM)).line_height(rems(16. / REM))
    }
    fn body(self) -> Self {
        self.text_size(rems(1.)).line_height(rems(20. / REM))
    }
    fn title(self) -> Self {
        self.text_size(rems(15. / REM)).line_height(rems(22. / REM)).font_weight(FontWeight::SEMIBOLD)
    }
    /// The amount of a receipt.
    fn figure(self) -> Self {
        self.text_size(rems(22. / REM)).line_height(rems(30. / REM)).font_weight(FontWeight::SEMIBOLD)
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
