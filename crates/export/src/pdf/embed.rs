//! Originals as parts of the PDF: pictures, and the pages of other PDFs without turning them into pictures.

use super::file::{Id, PdfFile, num, string};
use fast_image_resize::{IntoImageView, Resizer};
use image::metadata::Orientation;
use image::{ColorType, DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use std::collections::HashMap;
use std::io::{self, Cursor, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Something that can be drawn on a page.
pub struct Sheet {
    pub id: Id,
    /// As it is seen, in points; for pictures in pixels.
    pub w: f32,
    pub h: f32,
    /// From the coordinates of the object to a rectangle of `w` by `h` with the origin at the bottom left.
    pub matrix: [f32; 6],
    pub picture: bool,
    /// Drawn on top in the same coordinates: stamps, filled-in fields.
    pub over: Vec<(Id, [f32; 6])>,
}

/// Enough to read the smallest print on A4, and small enough to send 500 of them.
const LONG_SIDE: u32 = 2400;
const BIG: usize = 1_500_000;
/// Nobody prints more of a single file.
pub const MAX_PAGES: usize = 300;

/// Writes a picture. JPEGs of a reasonable size stay as they are, to the byte.
pub fn picture<W: Write>(f: &mut PdfFile<W>, data: &[u8]) -> io::Result<Option<Sheet>> {
    let Some((w, h, gray, jpeg)) = prepare(data) else { return Ok(None) };
    let id = f.reserve();
    let space = if gray { "Gray" } else { "RGB" };
    f.stream(id, format!("/Type/XObject/Subtype/Image/Width {w}/Height {h}/ColorSpace/Device{space}/BitsPerComponent 8/Filter/DCTDecode").as_bytes(), jpeg.as_deref().unwrap_or(data))?;
    let (w, h) = (w as f32, h as f32);
    Ok(Some(Sheet { id, w, h, matrix: [w, 0.0, 0.0, h, 0.0, 0.0], picture: true, over: vec![] }))
}

/// Size, whether gray, and the new JPEG if it cannot stay as it is.
fn prepare(data: &[u8]) -> Option<(u32, u32, bool, Option<Vec<u8>>)> {
    let reader = ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?;
    let format = reader.format()?;
    let mut decoder = reader.into_decoder().ok()?;
    let (w, h) = decoder.dimensions();
    let turned = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let (color, original) = (decoder.color_type(), decoder.original_color_type());
    let plain = matches!((color, original), (ColorType::L8, image::ExtendedColorType::L8) | (ColorType::Rgb8, image::ExtendedColorType::Rgb8));
    if format == ImageFormat::Jpeg && plain && turned == Orientation::NoTransforms && w.max(h) <= LONG_SIDE && data.len() <= BIG && data.ends_with(&[0xff, 0xd9]) {
        return Some((w, h, color == ColorType::L8, None));
    }
    let mut img = DynamicImage::from_decoder(decoder).ok()?;
    if w.max(h) > LONG_SIDE {
        // other kinds of pixels than these are rare and not worth the trouble
        if !matches!(img.color(), ColorType::L8 | ColorType::Rgb8 | ColorType::Rgba8) {
            img = DynamicImage::ImageRgba8(img.into_rgba8());
        }
        let part = |v: u32| ((v as u64 * LONG_SIDE as u64 / w.max(h) as u64) as u32).max(1);
        let mut small = DynamicImage::new(part(w), part(h), img.color());
        debug_assert!(img.pixel_type().is_some());
        Resizer::new().resize(&img, &mut small, None).ok()?;
        img = small;
    }
    img.apply_orientation(turned);
    let gray = !img.color().has_color();
    let img = flat(img, gray);
    let mut out = vec![];
    let (w, h) = (img.width(), img.height());
    let kind = if gray { jpeg_encoder::ColorType::Luma } else { jpeg_encoder::ColorType::Rgb };
    jpeg_encoder::Encoder::new(&mut out, 85).encode(img.as_bytes(), w.try_into().ok()?, h.try_into().ok()?, kind).ok()?;
    Some((w, h, gray, Some(out)))
}

/// What can be seen through becomes white, as on a screen.
fn flat(img: DynamicImage, gray: bool) -> DynamicImage {
    let img = if img.color().has_alpha() {
        let mut i = img.into_rgba8();
        for p in i.pixels_mut() {
            let a = p[3] as u32;
            for c in 0..3 {
                p[c] = ((p[c] as u32 * a + 255 * (255 - a)) / 255) as u8;
            }
            p[3] = 255;
        }
        DynamicImage::ImageRgba8(i)
    } else {
        img
    };
    if gray { DynamicImage::ImageLuma8(img.into_luma8()) } else { DynamicImage::ImageRgb8(img.into_rgb8()) }
}

/// Writes the pages of a PDF as they are, text stays text. Also says how many there really are. None if the file
/// cannot be read; then nothing of it is used.
pub fn pages<W: Write>(f: &mut PdfFile<W>, data: &[u8]) -> io::Result<Option<(Vec<Sheet>, usize)>> {
    // files from anywhere: a crash in the reader is not to take the whole export with it
    let Ok(Ok(doc)) = catch_unwind(|| Document::load_mem(data)) else { return Ok(None) };
    if doc.is_encrypted() && doc.encryption_state.is_none() {
        return Ok(None);
    }
    let Ok(plan) = catch_unwind(AssertUnwindSafe(|| {
        let all = doc.get_pages();
        let pages: Option<Vec<Page>> = all.values().take(MAX_PAGES).map(|id| page(&doc, *id)).collect();
        pages.map(|p| (p, all.len()))
    })) else {
        return Ok(None);
    };
    let Some((plan, count)) = plan.filter(|p| !p.0.is_empty()) else { return Ok(None) };
    let mut copy = Copier { doc: &doc, ids: HashMap::new(), queue: vec![] };
    let mut sheets = vec![];
    for p in plan {
        let id = f.reserve();
        let [x0, y0, x1, y1] = p.area;
        let mut dict = p.dict;
        dict.set("Type", "XObject");
        dict.set("Subtype", "Form");
        dict.set("BBox", vec![x0.into(), y0.into(), x1.into(), y1.into()]);
        copy.stream(f, id, &dict, &p.content)?;
        let over = p.over.into_iter().map(|(o, m)| (copy.id(f, o), m)).collect();
        let (w, h) = (x1 - x0, y1 - y0);
        let (w, h, matrix) = match p.turn {
            90 => (h, w, [0.0, -1.0, 1.0, 0.0, -y0, x1]),
            180 => (w, h, [-1.0, 0.0, 0.0, -1.0, x1, y1]),
            270 => (h, w, [0.0, 1.0, -1.0, 0.0, y1, -x0]),
            _ => (w, h, [1.0, 0.0, 0.0, 1.0, -x0, -y0]),
        };
        sheets.push(Sheet { id, w, h, matrix, picture: false, over });
    }
    copy.rest(f)?;
    Ok(Some((sheets, count)))
}

struct Page {
    /// Resources and transparency group, and how the content is packed.
    dict: Dictionary,
    content: Vec<u8>,
    area: [f32; 4],
    turn: i64,
    over: Vec<(ObjectId, [f32; 6])>,
}

fn follow<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a Object> {
    doc.dereference(o).ok().map(|(_, o)| o)
}

/// A value of a page, or of what it is part of.
fn inherited<'a>(doc: &'a Document, page: &'a Dictionary, key: &[u8]) -> Option<&'a Object> {
    let mut d = page;
    for _ in 0..50 {
        if let Some(v) = d.get(key).ok().and_then(|v| follow(doc, v)).filter(|v| !matches!(v, Object::Null)) {
            return Some(v);
        }
        d = follow(doc, d.get(b"Parent").ok()?)?.as_dict().ok()?;
    }
    None
}

fn numbers<const N: usize>(doc: &Document, o: &Object) -> Option<[f32; N]> {
    let a = follow(doc, o)?.as_array().ok()?;
    let v: Vec<f32> = a.iter().filter_map(|v| follow(doc, v)?.as_float().ok()).collect();
    v.try_into().ok()
}

fn area(doc: &Document, o: &Object) -> Option<[f32; 4]> {
    let [a, b, c, d] = numbers::<4>(doc, o)?;
    Some([a.min(c), b.min(d), a.max(c), b.max(d)])
}

fn page(doc: &Document, id: ObjectId) -> Option<Page> {
    let p = doc.get_dictionary(id).ok()?;
    let media = inherited(doc, p, b"MediaBox").and_then(|o| area(doc, o)).unwrap_or([0.0, 0.0, 595.0, 842.0]);
    let crop = inherited(doc, p, b"CropBox").and_then(|o| area(doc, o)).unwrap_or(media);
    let both = [media[0].max(crop[0]), media[1].max(crop[1]), media[2].min(crop[2]), media[3].min(crop[3])];
    let area = if both[2] - both[0] >= 1.0 && both[3] - both[1] >= 1.0 { both } else { media };
    if !(area[2] - area[0] >= 1.0 && area[3] - area[1] >= 1.0) {
        return None;
    }
    let turn = inherited(doc, p, b"Rotate").and_then(|o| o.as_i64().ok()).unwrap_or(0).rem_euclid(360);
    let mut dict = Dictionary::new();
    if let Some(r) = inherited(doc, p, b"Resources") {
        dict.set("Resources", r.clone());
    }
    if let Ok(g) = p.get(b"Group") {
        dict.set("Group", g.clone());
    }
    let content = content(doc, p, &mut dict)?;
    Some(Page { over: notes(doc, p), dict, content, area, turn })
}

/// One stream is taken as it is packed; several have to become one.
fn content(doc: &Document, p: &Dictionary, dict: &mut Dictionary) -> Option<Vec<u8>> {
    let parts: Vec<&Stream> = match p.get(b"Contents").ok().and_then(|o| follow(doc, o)) {
        Some(Object::Stream(s)) => vec![s],
        Some(Object::Array(a)) => a.iter().map(|o| follow(doc, o)?.as_stream().ok()).collect::<Option<_>>()?,
        _ => vec![],
    };
    if let [s] = parts[..] {
        for key in [b"Filter".as_slice(), b"DecodeParms"] {
            if let Ok(v) = s.dict.get(key) {
                dict.set(key, v.clone());
            }
        }
        return Some(s.content.clone());
    }
    let mut all = vec![];
    for s in parts {
        all.extend(s.get_plain_content().ok()?);
        all.push(b'\n');
    }
    dict.set("Filter", "FlateDecode");
    Some(super::file::deflate(&all))
}

/// The looks of fields, stamps and signatures, and where they belong.
fn notes(doc: &Document, p: &Dictionary) -> Vec<(ObjectId, [f32; 6])> {
    let list = p.get(b"Annots").ok().and_then(|o| follow(doc, o)).and_then(|o| o.as_array().ok());
    list.into_iter().flatten().take(2_000).filter_map(|o| note(doc, follow(doc, o)?.as_dict().ok()?)).collect()
}

fn note(doc: &Document, n: &Dictionary) -> Option<(ObjectId, [f32; 6])> {
    const HIDDEN: i64 = 2;
    const NO_VIEW: i64 = 32;
    if n.get(b"F").ok().and_then(|f| f.as_i64().ok()).unwrap_or(0) & (HIDDEN | NO_VIEW) != 0 {
        return None;
    }
    if matches!(n.get(b"Subtype").ok()?.as_name().ok()?, b"Popup" | b"Link") {
        return None;
    }
    let mut look = follow(doc, n.get(b"AP").ok()?)?.as_dict().ok()?.get(b"N").ok()?;
    // a check box has one for every state
    if let Some(Object::Dictionary(states)) = follow(doc, look) {
        look = states.get(n.get(b"AS").ok()?.as_name().ok()?).ok()?;
    }
    let id = look.as_reference().ok()?;
    let form = &follow(doc, look)?.as_stream().ok()?.dict;
    let to = area(doc, n.get(b"Rect").ok()?)?;
    let [x0, y0, x1, y1] = area(doc, form.get(b"BBox").ok()?)?;
    let m = form.get(b"Matrix").ok().and_then(|m| numbers::<6>(doc, m)).unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    let corners = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)].map(|(x, y)| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]));
    let least = corners.iter().fold((f32::MAX, f32::MAX), |a, c| (a.0.min(c.0), a.1.min(c.1)));
    let most = corners.iter().fold((f32::MIN, f32::MIN), |a, c| (a.0.max(c.0), a.1.max(c.1)));
    let (w, h) = (most.0 - least.0, most.1 - least.1);
    if !(w > 0.0 && h > 0.0) {
        return None;
    }
    let (sx, sy) = ((to[2] - to[0]) / w, (to[3] - to[1]) / h);
    Some((id, [sx, 0.0, 0.0, sy, to[0] - least.0 * sx, to[1] - least.1 * sy]))
}

/// Carries objects over under new numbers, each one once.
struct Copier<'d> {
    doc: &'d Document,
    ids: HashMap<ObjectId, Id>,
    queue: Vec<ObjectId>,
}

/// Of no use on a page, or only together with the rest of the document.
const LEAVE: [&[u8]; 6] = [b"StructParent", b"StructParents", b"Metadata", b"PieceInfo", b"OC", b"Length"];

impl Copier<'_> {
    fn id<W: Write>(&mut self, f: &mut PdfFile<W>, old: ObjectId) -> Id {
        *self.ids.entry(old).or_insert_with(|| {
            self.queue.push(old);
            f.reserve()
        })
    }

    fn rest<W: Write>(&mut self, f: &mut PdfFile<W>) -> io::Result<()> {
        while let Some(old) = self.queue.pop() {
            let id = self.ids[&old];
            match self.doc.get_object(old) {
                Ok(Object::Stream(s)) => self.stream(f, id, &s.dict, &s.content)?,
                Ok(o) => {
                    let mut b = vec![];
                    self.value(f, o, &mut b, 0);
                    f.object(id, &b)?;
                }
                Err(_) => f.object(id, b"null")?,
            }
        }
        Ok(())
    }

    fn stream<W: Write>(&mut self, f: &mut PdfFile<W>, id: Id, dict: &Dictionary, data: &[u8]) -> io::Result<()> {
        let mut b = vec![];
        self.entries(f, dict, &mut b, 0, true);
        f.stream(id, &b, data)
    }

    fn entries<W: Write>(&mut self, f: &mut PdfFile<W>, d: &Dictionary, b: &mut Vec<u8>, depth: usize, stream: bool) {
        for (k, v) in d.iter() {
            // only in streams: elsewhere it may be the name of a font or a picture
            if k == b"Parent" || stream && LEAVE.contains(&k.as_slice()) {
                continue;
            }
            name(k, b);
            b.push(b' ');
            self.value(f, v, b, depth + 1);
        }
    }

    fn value<W: Write>(&mut self, f: &mut PdfFile<W>, o: &Object, b: &mut Vec<u8>, depth: usize) {
        if depth > 100 {
            return b.extend(b"null");
        }
        match o {
            Object::Null => b.extend(b"null"),
            Object::Boolean(v) => b.extend(v.to_string().as_bytes()),
            Object::Integer(v) => b.extend(v.to_string().as_bytes()),
            // small factors in matrices of fonts need all their digits
            Object::Real(v) => b.extend(if v.is_finite() { format!("{v}") } else { "0".into() }.as_bytes()),
            Object::Name(n) => name(n, b),
            Object::String(s, _) => {
                b.push(b'<');
                s.iter().for_each(|c| b.extend(format!("{c:02X}").as_bytes()));
                b.push(b'>');
            }
            Object::Array(a) => {
                b.push(b'[');
                for v in a {
                    self.value(f, v, b, depth + 1);
                    b.push(b' ');
                }
                b.push(b']');
            }
            Object::Dictionary(d) => {
                b.extend(b"<<");
                self.entries(f, d, b, depth, false);
                b.extend(b">>");
            }
            // only on its own, never inside something
            Object::Stream(_) => b.extend(b"null"),
            Object::Reference(id) => {
                let id = self.id(f, *id);
                b.extend(format!("{id} 0 R").as_bytes());
            }
        }
    }
}

fn name(n: &[u8], b: &mut Vec<u8>) {
    b.push(b'/');
    for c in n {
        if c.is_ascii_graphic() && !b"()<>[]{}/%#".contains(c) { b.push(*c) } else { b.extend(format!("#{c:02X}").as_bytes()) }
    }
}

/// Draws it with the lower left corner at a place, `scale` times as large.
pub fn draw(s: &Sheet, x: f32, y: f32, scale: f32) -> String {
    let m = |m: [f32; 6]| m.map(num6).join(" ");
    // it expects to begin with black and thin lines, not with what was drawn before
    let mut c = format!("q 0 g 0 G 1 w {} 0 0 {} {} {} cm {} cm /X{} Do", num6(scale), num6(scale), num(x), num(y), m(s.matrix), s.id);
    for (id, at) in &s.over {
        c.push_str(&format!(" q {} cm /X{id} Do Q", m(*at)));
    }
    c.push_str(" Q\n");
    c
}

/// Factors need more digits than places.
fn num6(v: f32) -> String {
    if v.is_finite() { format!("{v:.6}") } else { "0".into() }
}

pub fn resources(s: &Sheet) -> String {
    std::iter::once(s.id).chain(s.over.iter().map(|o| o.0)).collect::<std::collections::BTreeSet<_>>().iter().map(|i| format!("/X{i} {i} 0 R")).collect()
}

/// A bookmark and what it leads to.
pub struct Mark {
    pub title: String,
    pub page: Id,
    pub children: Vec<Mark>,
}

/// Writes the bookmarks and returns the number of their root.
pub fn outline<W: Write>(f: &mut PdfFile<W>, marks: &[Mark]) -> io::Result<Id> {
    let root = f.reserve();
    let (first, last, _) = level(f, marks, root)?;
    f.object(root, format!("<</Type/Outlines/First {first} 0 R/Last {last} 0 R/Count {}>>", marks.len()).as_bytes())?;
    Ok(root)
}

fn level<W: Write>(f: &mut PdfFile<W>, marks: &[Mark], parent: Id) -> io::Result<(Id, Id, usize)> {
    let ids: Vec<Id> = marks.iter().map(|_| f.reserve()).collect();
    for (i, m) in marks.iter().enumerate() {
        let mut o = format!("<</Title{}/Parent {parent} 0 R/Dest[{} 0 R/Fit]", string(&m.title), m.page);
        if i > 0 {
            o.push_str(&format!("/Prev {} 0 R", ids[i - 1]));
        }
        if let Some(n) = ids.get(i + 1) {
            o.push_str(&format!("/Next {n} 0 R"));
        }
        if !m.children.is_empty() {
            let (first, last, n) = level(f, &m.children, ids[i])?;
            // closed at first: 500 receipts are no overview
            o.push_str(&format!("/First {first} 0 R/Last {last} 0 R/Count -{n}"));
        }
        o.push_str(">>");
        f.object(ids[i], o.as_bytes())?;
    }
    Ok((ids.first().copied().unwrap_or(0), ids.last().copied().unwrap_or(0), ids.len()))
}
