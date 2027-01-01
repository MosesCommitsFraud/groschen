//! The files as they were handed in: to save, and to open with another program.

use crate::desk::Desk;
use gpui_kit::*;
use groschen_model::FileRef;
use std::path::PathBuf;

/// The name a file gets on this computer. What it is called comes from somebody else, so it may not lead into another
/// folder, and its ending says what is inside: a receipt called "Rechnung.exe" must never be started.
fn safe_name(f: &FileRef) -> String {
    let ending = match f.kind.as_str() {
        "application/pdf" => "pdf",
        "text/xml" => "xml",
        "image/png" => "png",
        "image/webp" => "webp",
        "image/heic" => "heic",
        "image/tiff" => "tif",
        _ => "jpg",
    };
    let clean: String = f.name.chars().map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '-' } else { c }).collect();
    let stem = match clean.rsplit_once('.') {
        Some((s, e)) if e.len() <= 5 => s,
        _ => &clean,
    };
    let stem: String = stem.trim_matches([' ', '.']).chars().take(100).collect();
    format!("{}.{ending}", if stem.is_empty() { "Beleg" } else { &stem })
}

impl Desk {
    fn shown_file(&self, cx: &App) -> Option<FileRef> {
        let at = self.viewer.read(cx).page()?.file;
        self.open_receipt()?.files.get(at).cloned()
    }

    pub fn save_original(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.shown_file(cx) else { return };
        let dir = dirs::download_dir().or_else(dirs::home_dir).unwrap_or_default();
        let (client, asked) = (self.client.clone(), cx.prompt_for_new_path(&dir, Some(&safe_name(&f))));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(to))) = asked.await else { return };
            let done = match client.file(&f.id).await {
                Ok(from) => cx.background_spawn(async move { std::fs::copy(from, to) }).await.map(drop).map_err(|e| format!("Das Speichern hat nicht geklappt ({e}).")),
                Err(e) => Err(e.to_string()),
            };
            if let Err(e) = done {
                this.update(cx, |this, cx| this.say(e, cx)).ok();
            }
        })
        .detach();
    }

    pub fn open_original(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.shown_file(cx) else { return };
        let client = self.client.clone();
        cx.spawn_in(window, async move |this, cx| {
            let found = match client.file(&f.id).await {
                Ok(from) => cx.background_spawn(async move { copy_to_open(from, &f) }).await.map_err(|e| format!("Die Datei lässt sich nicht öffnen ({e}).")),
                Err(e) => Err(e.to_string()),
            };
            this.update(cx, |this, cx| match found {
                Ok(p) => cx.open_with_system(&p),
                Err(e) => this.say(e, cx),
            })
            .ok();
        })
        .detach();
    }
}

/// A copy with its real name: other programs go by the ending, and must not change the original.
fn copy_to_open(from: PathBuf, f: &FileRef) -> std::io::Result<PathBuf> {
    let dir = std::env::temp_dir().join("Groschen").join(f.id.chars().take(16).collect::<String>());
    std::fs::create_dir_all(&dir)?;
    let to = dir.join(safe_name(f));
    std::fs::copy(from, &to)?;
    Ok(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn names_from_others_do_no_harm() {
        let n = |name: &str, kind: &str| safe_name(&FileRef { name: name.into(), kind: kind.into(), ..Default::default() });
        assert_eq!(n("Rechnung 12.PDF", "application/pdf"), "Rechnung 12.pdf");
        assert_eq!(n("Rechnung.exe", "application/pdf"), "Rechnung.pdf");
        assert_eq!(n("..\\..\\Autostart\\x.lnk", "image/jpeg"), "-..-Autostart-x.jpg");
        assert_eq!(n("", "text/xml"), "Beleg.xml");
        assert_eq!(n("vom 13. Januar", "image/png"), "vom 13. Januar.png");
    }
}
