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
    /// When somebody last proved that way to be the one at this computer, in seconds since 1970.
    pub confirmed: Option<i64>,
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
    #[serde(skip)]
    file: Option<PathBuf>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self { theme: Choice::System, window: None, maximized: false, grouped: None, folded: false, confirm_all: true, confirmed: None, export: 0, export_dir: None, still: false, start_receipts: false, go_on: true, auto_update: true, file: None }
    }
}

/// Whoever has proved to be the one at this computer is not asked again for a week, also after a restart.
const TRUSTED: i64 = 7 * 24 * 3600;

impl Prefs {
    /// Whether everybody's receipts are shown without asking first.
    pub fn is_trusted(&self, now: i64) -> bool {
        // a clock that was set back counts for nothing
        !self.confirm_all || self.confirmed.is_some_and(|at| (0..TRUSTED).contains(&(now - at)))
    }

    pub fn load(dir: &Path) -> Self {
        let file = dir.join("app.json");
        let mut p: Self = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        p.file = Some(file);
        p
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
    fn nobody_is_asked_twice_in_a_week() {
        let day = 24 * 3600;
        let mut p = Prefs::default();
        assert!(!p.is_trusted(100 * day));
        p.confirmed = Some(100 * day);
        assert_eq!([99, 100, 106, 107].map(|d| p.is_trusted(d * day)), [false, true, true, false]);
        p.confirm_all = false;
        assert!(p.is_trusted(0));
    }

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
