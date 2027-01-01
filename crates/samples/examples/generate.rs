//! Draws the receipts of this crate: `cargo run -p groschen-samples --example generate`

use groschen_samples::{ALL, Sample, till_code};
use image::codecs::jpeg::JpegEncoder;
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Tree};
use std::fmt::Write;

const SIZE: f32 = 20.;

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace(' ', "\u{a0}")
}

fn svg(s: &Sample) -> String {
    let (w, pad) = if s.sheet { (1000., 90.) } else { (520., 36.) };
    let mut y = pad + 30.;
    let mut body = String::new();
    for l in s.lines {
        if *l == "#" {
            let qr = qrcode::QrCode::with_error_correction_level(till_code(s.name).expect("a code"), qrcode::EcLevel::M).unwrap();
            let (n, c) = (qr.width(), qr.to_colors());
            let (m, left) = (4., (w - qr.width() as f32 * 4.) / 2.);
            for (i, _) in c.iter().enumerate().filter(|(_, c)| **c == qrcode::Color::Dark) {
                write!(body, r##"<rect x="{}" y="{}" width="{m}" height="{m}" fill="#1b1b1b"/>"##, left + (i % n) as f32 * m, y - 10. + (i / n) as f32 * m).unwrap();
            }
            y += n as f32 * m + 30.;
            continue;
        }
        let (size, weight, anchor, x, t) = match l.as_bytes().first() {
            Some(b'=') => (if s.sheet { 40. } else { 30. }, 500, "middle", w / 2., &l[1..]),
            Some(b'-') => (SIZE - 2., 400, "middle", w / 2., &l[1..]),
            Some(b'*') => (SIZE + 1., 500, "start", pad, &l[1..]),
            _ => (SIZE, 400, "start", pad, *l),
        };
        let (left, right) = t.split_once('\t').unwrap_or((t, ""));
        let mut text = |x: f32, anchor: &str, t: &str| write!(body, r##"<text x="{x}" y="{y}" font-family="Geist Mono" font-size="{size}" font-weight="{weight}" text-anchor="{anchor}" fill="#1b1b1b">{}</text>"##, escape(t)).unwrap();
        text(x, anchor, left);
        if !right.is_empty() {
            text(w - pad, "end", right);
        }
        y += if size > 25. { size * 1.5 } else { 31. };
    }
    let h = if s.sheet { 1414. } else { y + 20. };
    let (bw, bh) = (w + 80., h + 80.);
    // each lies a little differently on the table
    let turn = (s.name.bytes().map(u32::from).sum::<u32>() % 5) as f32 * 0.5 - 1.;
    format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {bw} {bh}" width="{bw}" height="{bh}"><rect width="100%" height="100%" fill="#8d8a84"/><g transform="rotate({turn} {} {}) translate(40 40)"><rect width="{w}" height="{h}" fill="#fbfaf6"/>{body}</g></svg>"##, bw / 2., bh / 2.)
}

fn main() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/files/");
    let mut o = Options::default();
    for f in [include_bytes!("../fonts/GeistMono-Regular.ttf").as_slice(), include_bytes!("../fonts/GeistMono-Medium.ttf")] {
        o.fontdb_mut().load_font_data(f.to_vec());
    }
    for s in ALL {
        let tree = Tree::from_str(&svg(s), &o).unwrap();
        let size = tree.size().to_int_size();
        let mut map = Pixmap::new(size.width(), size.height()).unwrap();
        resvg::render(&tree, Transform::default(), &mut map.as_mut());
        let rgb: Vec<u8> = map.data().chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        let mut out = vec![];
        JpegEncoder::new_with_quality(&mut out, 70).encode(&rgb, size.width(), size.height(), image::ExtendedColorType::Rgb8).unwrap();
        println!("{} {} KB", s.name, out.len() / 1000);
        std::fs::write(format!("{dir}{}.jpg", s.name), out).unwrap();
    }
}
