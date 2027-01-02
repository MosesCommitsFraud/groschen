//! What the app remembers about itself on this computer.

use crate::theme::Choice;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub theme: Choice,
    /// Left, top, width, height of the window when it is not maximised.
    pub window: Option<[f32; 4]>,
    pub maximized: bool,
    /// One of `GroupBy::ALL`, or none: one list after the other.
    pub grouped: Option<usize>,
    /// Only the icons of the bar on the left.
    pub folded: bool,
    /// Ask for Windows Hello or Touch ID before the receipts of everybody are shown.
    pub confirm_all: bool,
    /// What was put together last, one of `groschen_export::Kind::ALL`, and where it was saved.
    pub export: usize,
    pub export_dir: Option<PathBuf>,
    /// Nothing moves, whatever the system says.
    pub still: bool,
    /// Starts with the receipts instead of the overview.
    pub start_receipts: bool,
    /// Once a receipt is checked, the next one opens.
    pub go_on: bool,
    /// Looks for new versions now and then.
    pub auto_update: bool,
    pub letters: Letters,
    /// What is dictated in, "de"; "auto" = the model finds out.
    pub speaks: String,
    /// Name of the microphone; empty = the one the system prefers.
    pub microphone: String,
    #[serde(skip)]
    file: Option<PathBuf>,
}

/// How large everything is written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Letters {
    Small,
    #[default]
    Normal,
    Large,
}

impl Letters {
    pub const ALL: [Letters; 3] = [Letters::Small, Letters::Normal, Letters::Large];

    pub fn name(self) -> &'static str {
        match self {
            Letters::Small => "Klein",
            Letters::Normal => "Normal",
            Letters::Large => "Groß",
        }
    }

    /// Of the window, in which all type is measured.
    pub fn size(self) -> f32 {
        match self {
            Letters::Small => 13.,
            Letters::Normal => crate::theme::REM,
            Letters::Large => 15.5,
        }
    }
}

impl Default for Prefs {
    fn default() -> Self {
        Self { theme: Choice::System, window: None, maximized: false, grouped: None, folded: false, confirm_all: true, export: 0, export_dir: None, still: false, start_receipts: false, go_on: true, auto_update: true, letters: Letters::Normal, speaks: "de".into(), microphone: String::new(), file: None }
    }
}

impl Prefs {
    pub fn load(dir: &Path) -> Self {
        let file = dir.join("app.json");
        let mut p: Self = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        p.file = Some(file);
        p
    }

    /// As the server wants it; None = it is to find out.
    pub fn spoken_language(&self) -> Option<String> {
        (self.speaks != "auto").then(|| self.speaks.clone())
    }

    pub fn apply_motion(&self, cx: &mut gpui_kit::App) {
        use gpui_kit::base::{ReduceMotionPreference, set_reduce_motion_preference};
        set_reduce_motion_preference(if self.still { ReduceMotionPreference::Reduce } else { ReduceMotionPreference::System }, cx);
    }

    /// Losing these is no harm, so nobody is told when it does not work.
    pub fn save(&self) {
        if let (Some(f), Ok(b)) = (&self.file, serde_json::to_vec_pretty(self)) {
            if let Some(d) = f.parent() {
                std::fs::create_dir_all(d).ok();
            }
            std::fs::write(f, b).ok();
        }
    }
}

/// The folder of this app in the user's profile.
pub fn home() -> PathBuf {
    if let Some(d) = std::env::var_os("GROSCHEN_DIR") {
        return d.into();
    }
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("Groschen")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survive_a_restart_and_a_broken_file() {
        let dir = std::env::temp_dir().join(format!("groschen-prefs-{}", std::process::id()));
        let mut p = Prefs::load(&dir);
        (p.theme, p.window, p.grouped) = (Choice::Dark, Some([10., 20., 900., 700.]), Some(2));
        p.save();
        assert_eq!(Prefs::load(&dir), p);
        std::fs::write(dir.join("app.json"), "{ kaputt").unwrap();
        assert_eq!(Prefs::load(&dir).grouped, None);
        std::fs::remove_dir_all(dir).ok();
    }
}
