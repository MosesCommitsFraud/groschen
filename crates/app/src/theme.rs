//! The look: colours, type and measures. Everything drawn takes them from here.

use gpui_kit::*;

/// Font size of the window; all type is given in `rem` of it.
pub const REM: f32 = 14.;
/// Bars at the top and bottom of every pane, so that their hairlines meet.
pub const BAR: f32 = 48.;
pub const TITLE_BAR: f32 = 44.;
/// Every button, field and select.
pub const CONTROL: f32 = 30.;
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
    pub fn light() -> Self {
        Self {
            dark: false,
            canvas: c(0xf4eee3),
            surface: c(0xfdfbf7),
            raised: c(0xffffff),
            ink: c(0x1a2420),
            muted: c(0x646e68),
            faint: c(0x979d97),
            line: c(0xe7e0d2),
            line_strong: c(0xd3cab8),
            field: c(0xf5f0e6),
            field_hover: c(0xeee7d9),
            hover: c(0xf7f3ea),
            selected: c(0xe3ebe3),
            accent: c(0x1d4b3e),
            accent_hover: c(0x2a5f50),
            on_accent: c(0xfbf6ec),
            warn: c(0x8f5a0c),
            warn_soft: c(0xf9eccd),
            danger: c(0x9f3526),
            shadow: hsla(0.1, 0.3, 0.15, 0.16),
        }
    }

    pub fn dark() -> Self {
        Self {
            dark: true,
            canvas: c(0x0f1412),
            surface: c(0x151b18),
            raised: c(0x1d2521),
            ink: c(0xede7db),
            muted: c(0x9aa49d),
            faint: c(0x69736c),
            line: c(0x232c27),
            line_strong: c(0x36423b),
            // see-through, because fields stand on the window as well as on dialogs
            field: alpha(c(0xede7db), 0.045),
            field_hover: c(0x29352e),
            hover: c(0x19201c),
            selected: c(0x20332b),
            accent: c(0x7fb8a4),
            accent_hover: c(0x95c8b6),
            on_accent: c(0x0f1f19),
            warn: c(0xdcae62),
            warn_soft: c(0x2f2818),
            danger: c(0xe2917f),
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
        self.text_size(rems(16. / REM)).line_height(rems(22. / REM)).font_weight(FontWeight::SEMIBOLD)
    }
    /// The amount of a receipt.
    fn figure(self) -> Self {
        self.text_size(rems(24. / REM)).line_height(rems(32. / REM)).font_weight(FontWeight::SEMIBOLD)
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
