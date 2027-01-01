//! Pictures of the pages of a PDF.

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

const MOST: usize = 30;
/// In points of the picture. A4 is readable and still small at this height.
const LONG: f32 = 2000.;
/// Till rolls are long and narrow.
const NARROW: f32 = 900.;
const LONGEST: f32 = 8000.;
const TIME: Duration = Duration::from_secs(60);

/// JPEGs, or None when there is nothing to show. Files come from strangers: a thread of its own, so that one that
/// crashes or never ends costs nothing but this file.
pub fn pages(data: &[u8]) -> Option<Vec<Vec<u8>>> {
    let (tx, rx) = channel();
    let data = data.to_vec();
    std::thread::Builder::new()
        .name("pdf".into())
        .stack_size(32 << 20)
        .spawn(move || {
            let end = Instant::now() + TIME;
            let Ok(pdf) = Pdf::new(data) else { return };
            let cache = RenderCache::new();
            for page in pdf.pages().iter().take(MOST).take_while(|_| Instant::now() < end) {
                let (w, h) = page.render_dimensions();
                if !(w > 0. && h > 0.) {
                    continue;
                }
                let s = (LONG / w.max(h)).max((NARROW / w).min(LONGEST / h)).min(LONGEST / w.max(h));
                let p = hayro::render(page, &cache, &InterpreterSettings::default(), &RenderSettings::default(), &PixmapSettings { x_scale: s, y_scale: s, bg_color: WHITE });
                let (w, h) = (p.width() as u32, p.height() as u32);
                let rgb = p.data_as_u8_slice().as_chunks::<4>().0.iter().flat_map(|c| [c[0], c[1], c[2]]).collect();
                if let Some(j) = image::RgbImage::from_raw(w, h, rgb).and_then(|i| crate::jpeg(&i))
                    && tx.send(j).is_err()
                {
                    return;
                }
            }
        })
        .ok()?;
    let end = Instant::now() + TIME;
    let mut out = vec![];
    while let Ok(p) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
        out.push(p);
    }
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    /// The smallest PDF with a black square of 50 points in the lower left corner of each page.
    fn sample(pages: usize, w: u32, h: u32) -> Vec<u8> {
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut at = vec![];
        let mut add = |out: &mut Vec<u8>, s: String| {
            at.push(out.len());
            out.extend(s.into_bytes());
        };
        let kids: String = (0..pages).map(|i| format!("{} 0 R ", i + 4)).collect();
        add(&mut out, "1 0 obj <</Type/Catalog/Pages 2 0 R>> endobj\n".into());
        add(&mut out, format!("2 0 obj <</Type/Pages/Count {pages}/Kids[{kids}]>> endobj\n"));
        add(&mut out, "3 0 obj <</Length 15>> stream\n0 0 50 50 re f \nendstream endobj\n".into());
        for i in 0..pages {
            add(&mut out, format!("{} 0 obj <</Type/Page/Parent 2 0 R/MediaBox[0 0 {w} {h}]/Contents 3 0 R>> endobj\n", i + 4));
        }
        let x = out.len();
        out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", at.len() + 1).into_bytes());
        at.iter().for_each(|a| out.extend(format!("{a:010} 00000 n \n").into_bytes()));
        out.extend(format!("trailer <</Size {}/Root 1 0 R>>\nstartxref\n{x}\n%%EOF", at.len() + 1).into_bytes());
        out
    }

    #[test]
    fn pages_are_drawn_on_white() {
        let p = super::pages(&sample(3, 595, 842)).unwrap();
        assert_eq!(p.len(), 3);
        let i = image::load_from_memory(&p[1]).unwrap().into_luma8();
        assert!(i.height() >= 1990 && i.height() <= 2001, "{:?}", i.dimensions());
        assert!(i.get_pixel(20, i.height() - 20)[0] < 30 && i.get_pixel(20, 20)[0] > 240);
    }

    #[test]
    fn a_till_roll_stays_readable() {
        let p = super::pages(&sample(1, 200, 1200)).unwrap();
        let i = image::load_from_memory(&p[0]).unwrap();
        assert!(i.width() >= 890 && i.height() <= 8000, "{}x{}", i.width(), i.height());
        assert!(super::pages(b"%PDF-1.4 broken").is_none());
    }
}
