//! Writes a made-up month as PDF, ZIP and Excel into a folder and draws the pages of the PDF, to look at them.
//!
//!     cargo run -p groschen-export --example preview -- <folder> [receipts]
//!
//! With a number it takes that many receipts, each with a photo of 12 megapixels, and draws nothing: to see how long
//! it takes and how much memory it needs.

#[path = "../tests/common/mod.rs"]
mod common;

use groschen_export::{Kind, export_to, file_name};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};
use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("a folder"));
    std::fs::create_dir_all(&dir).expect("the folder");
    let (mut selection, mut store) = common::month();
    let many: Option<usize> = std::env::args().nth(2).map(|n| n.parse().expect("a number"));
    if let Some(n) = many {
        let photo = common::add(&mut store, "foto.jpg", "image/jpeg", common::photo());
        selection.receipts = selection.receipts.into_iter().cycle().take(n).enumerate().map(|(i, r)| groschen_model::Receipt { id: format!("{i:026}"), files: vec![photo.clone()], ..r }).collect();
    }
    for kind in Kind::ALL {
        let path = dir.join(file_name(kind, &selection));
        let begin = std::time::Instant::now();
        let report = export_to(kind, &selection, &common::load(&store), &path, &mut |_| true).expect("the export");
        println!("{} {:?} {} missing {:?}", path.display(), begin.elapsed(), report.receipts, report.missing);
    }
    if many.is_some() {
        return;
    }
    let pdf = Pdf::new(std::fs::read(dir.join(file_name(Kind::Pdf, &selection))).expect("the PDF")).expect("a PDF that can be read");
    let cache = RenderCache::new();
    for (i, page) in pdf.pages().iter().enumerate() {
        let picture = render(page, &cache, &InterpreterSettings::default(), &RenderSettings::default(), &PixmapSettings { x_scale: 1.8, y_scale: 1.8, bg_color: WHITE });
        std::fs::write(dir.join(format!("seite-{:02}.png", i + 1)), picture.into_png().expect("a picture")).expect("the picture");
    }
}
