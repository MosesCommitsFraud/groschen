//! Draws the receipts of this crate: `cargo run -p groschen-samples --example generate`

use groschen_samples::{ALL, HARD, INVOICE_LINES, OFFICE, Sample, till_code};
use image::codecs::jpeg::JpegEncoder;
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Tree};
use lopdf::{Dictionary, Document, Object, Stream, StringFormat, dictionary};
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

/// What a hand in bad light makes of it. The same every time.
fn spoil(rgb: Vec<u8>, w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbImage::from_raw(w, h, rgb).unwrap();
    let mut img = image::imageops::blur(&img, 1.6);
    let mut seed = 7u32;
    for (x, y, p) in img.enumerate_pixels_mut() {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let noise = (seed >> 24) as f32 / 255. * 36. - 18.;
        let light = 0.72 - 0.4 * (x as f32 / w as f32) * (y as f32 / h as f32);
        p.0 = p.0.map(|c| (c as f32 * light + 22. + noise).clamp(0., 255.) as u8);
    }
    img.into_raw()
}

const A4: (f32, f32) = (595., 842.);

fn pdf(content: Vec<u8>, resources: Dictionary, mut doc: Document, more: Dictionary) -> Vec<u8> {
    let pages = doc.new_object_id();
    let content = doc.add_object(Stream::new(dictionary! {}, content));
    let page = doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages, "Contents" => content, "Resources" => resources, "MediaBox" => vec![0.into(), 0.into(), A4.0.into(), A4.1.into()] });
    doc.objects.insert(pages, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 }));
    let mut root = dictionary! { "Type" => "Catalog", "Pages" => pages };
    root.extend(&more);
    let root = doc.add_object(root);
    doc.trailer.set("Root", root);
    doc.compress();
    let mut out = vec![];
    doc.save_to(&mut out).unwrap();
    out
}

/// The invoice with real text, and with the XML inside or not.
fn invoice(xml: Option<&[u8]>) -> Vec<u8> {
    let mut doc = Document::with_version("1.7");
    let font = |name: &str| dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => name, "Encoding" => "WinAnsiEncoding" };
    let (plain, bold) = (doc.add_object(font("Courier")), doc.add_object(font("Courier-Bold")));
    let mut c: Vec<u8> = vec![];
    let mut y = 770.;
    for l in INVOICE_LINES {
        let (f, size, t) = match l.as_bytes().first() {
            Some(b'=') => ("B", 18., &l[1..]),
            Some(b'*') => ("B", 11., &l[1..]),
            _ => ("R", 11., *l),
        };
        let (left, right) = t.split_once('\t').unwrap_or((t, ""));
        // every letter of Courier is 0.6 wide
        for (x, t) in [(60., left), (535. - right.chars().count() as f32 * size * 0.6, right)] {
            if !t.is_empty() {
                c.extend(format!("BT /{f} {size} Tf {x} {y} Td (").bytes());
                c.extend(t.chars().flat_map(|c| if "()".contains(c) { vec![b'\\', c as u8] } else { vec![c as u8] }));
                c.extend(b") Tj ET\n");
            }
        }
        y -= size * 1.7;
    }
    let more = match xml {
        None => dictionary! {},
        Some(x) => {
            let file = doc.add_object(Stream::new(dictionary! { "Type" => "EmbeddedFile", "Subtype" => "text/xml" }, x.to_vec()));
            let name = Object::String(b"factur-x.xml".to_vec(), StringFormat::Literal);
            let spec = doc.add_object(dictionary! { "Type" => "Filespec", "F" => name.clone(), "UF" => name.clone(), "AFRelationship" => "Alternative", "EF" => dictionary! { "F" => file, "UF" => file } });
            dictionary! { "AF" => vec![spec.into()], "Names" => dictionary! { "EmbeddedFiles" => dictionary! { "Names" => vec![name, spec.into()] } } }
        }
    };
    pdf(c, dictionary! { "Font" => dictionary! { "R" => plain, "B" => bold } }, doc, more)
}

/// A page with nothing but a picture on it.
fn scan(s: &Sample) -> Vec<u8> {
    let img = image::load_from_memory(s.picture).unwrap();
    let (w, h) = (img.width(), img.height());
    let mut doc = Document::with_version("1.7");
    let picture = doc.add_object(Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => w as i64, "Height" => h as i64, "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8, "Filter" => "DCTDecode" },
        s.picture.to_vec(),
    ));
    let scale = (500. / w as f32).min(760. / h as f32);
    let c = format!("q {} 0 0 {} 47 40 cm /P Do Q", w as f32 * scale, h as f32 * scale);
    pdf(c.into_bytes(), dictionary! { "XObject" => dictionary! { "P" => picture } }, doc, dictionary! {})
}

fn main() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/files/");
    let mut o = Options::default();
    for f in [include_bytes!("../fonts/GeistMono-Regular.ttf").as_slice(), include_bytes!("../fonts/GeistMono-Medium.ttf")] {
        o.fontdb_mut().load_font_data(f.to_vec());
    }
    for s in ALL.into_iter().chain(HARD) {
        let tree = Tree::from_str(&svg(s), &o).unwrap();
        let size = tree.size().to_int_size();
        let mut map = Pixmap::new(size.width(), size.height()).unwrap();
        resvg::render(&tree, Transform::default(), &mut map.as_mut());
        let mut rgb: Vec<u8> = map.data().chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        if s.name == "kiosk" {
            rgb = spoil(rgb, size.width(), size.height());
        }
        let mut out = vec![];
        JpegEncoder::new_with_quality(&mut out, 70).encode(&rgb, size.width(), size.height(), image::ExtendedColorType::Rgb8).unwrap();
        println!("{} {} KB", s.name, out.len() / 1000);
        std::fs::write(format!("{dir}{}.jpg", s.name), out).unwrap();
    }
    std::fs::write(format!("{dir}rechnung.pdf"), invoice(None)).unwrap();
    std::fs::write(format!("{dir}rechnung-zugferd.pdf"), invoice(Some(&std::fs::read(format!("{dir}rechnung-cii.xml")).unwrap()))).unwrap();
    std::fs::write(format!("{dir}scan.pdf"), scan(&OFFICE)).unwrap();
}
