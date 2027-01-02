//! The icons: Phosphor, regular. The kit asks for its own by name and gets ours.

use gpui_kit::{AssetSource, Result, SharedString};
use rust_embed::RustEmbed;
use std::borrow::Cow;

#[derive(RustEmbed)]
#[folder = "assets/"]
struct Embedded;

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match path {
            "app/icon.svg" => return Ok(Some(Cow::Borrowed(include_bytes!("../../../assets/icon.svg")))),
            // up to 32 points: two coins, so that the gaps stay open. GPUI draws a picture at the size it gives itself
            // and scales that without smoothing, so this one has to say how small it will be.
            "app/icon-small.svg" => return Ok(Some(Cow::Owned(include_str!("../../../assets/icon-klein.svg").replacen("<svg ", "<svg width=\"22\" height=\"22\" ", 1).into_bytes()))),
            "app/icon-about.svg" => return Ok(Some(Cow::Owned(include_str!("../../../assets/icon.svg").replacen("<svg ", "<svg width=\"56\" height=\"56\" ", 1).into_bytes()))),
            _ => {}
        }
        let path = match path {
            "icons/close.svg" | "icons/circle-x.svg" => "icons/x.svg",
            "icons/chevron-down.svg" => "icons/caret-down.svg",
            "icons/search.svg" => "icons/magnifying-glass.svg",
            p => p,
        };
        Ok(Embedded::get(path).map(|f| f.data))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(Embedded::iter().filter(|p| p.starts_with(path)).map(|p| p.to_string().into()).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every icon named in the code is there, and none is packed without need.
    #[test]
    fn icons_and_code_match() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut code = String::new();
        let mut dirs = vec![src];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                if e.path().is_dir() {
                    dirs.push(e.path());
                } else {
                    code += &std::fs::read_to_string(e.path()).unwrap();
                }
            }
        }
        for i in Embedded::iter().filter(|i| i.ends_with(".svg")) {
            let name = i.trim_start_matches("icons/").trim_end_matches(".svg");
            assert!(code.contains(&format!("\"{name}\"")) || code.contains(&format!("icons/{name}.svg")), "{name} is not used");
        }
        for part in code.split("icon(\"").skip(1) {
            let name = part.split('"').next().unwrap();
            if !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
                assert!(Embedded::get(&format!("icons/{name}.svg")).is_some(), "{name} is missing");
            }
        }
    }
}
