//! The text and the embedded files of a PDF.
//!
//! PDFs come from strangers and the parsers are not made for hostile ones. What is easy to tell is refused before; the
//! rest is up to the limits of the process this runs in, see `apart`. In the tests it is only a thread with a time limit.

use flate2::read::ZlibDecoder;
use lopdf::{Dictionary, Document, Object, ObjectId};
use pdf_extract::{MediaBox, OutputDev, OutputError, Transform};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

pub const MAX_SIZE: usize = 40 * 1024 * 1024;
/// Of everything packed in the file together.
const MAX_UNPACKED: u64 = 120 * 1024 * 1024;
const MAX_PAGES: usize = 40;
const MAX_CHARS: usize = 200_000;
/// Of all embedded files together.
const MAX_XML: usize = 10 * 1024 * 1024;
const TIME: Duration = Duration::from_secs(20);

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Content {
    /// Lines from top to bottom, pages separated by a form feed.
    pub text: String,
    /// Embedded XML files.
    pub xml: Vec<Vec<u8>>,
    pub pages: usize,
}

/// A thread that ran out of time cannot be stopped; a few of them are the most there may be.
static STUCK: AtomicUsize = AtomicUsize::new(0);

/// None when the file is broken, encrypted or dangerous.
pub fn read(data: Vec<u8>) -> Option<Content> {
    if data.len() > MAX_SIZE || STUCK.load(Ordering::Relaxed) >= 2 {
        return None;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    STUCK.fetch_add(1, Ordering::Relaxed);
    std::thread::spawn(move || {
        let done = here(data);
        STUCK.fetch_sub(1, Ordering::Relaxed);
        tx.send(done).ok();
    });
    rx.recv_timeout(TIME).ok().flatten()
}

/// Without a time limit.
pub fn here(data: Vec<u8>) -> Option<Content> {
    let work = move || std::panic::catch_unwind(|| inner(&data)).ok().flatten();
    // deeply nested files need a deep stack
    std::thread::Builder::new().name("pdf".into()).stack_size(32 * 1024 * 1024).spawn(work).ok()?.join().ok().flatten()
}

fn inner(data: &[u8]) -> Option<Content> {
    if unpacked(data) > MAX_UNPACKED {
        return None;
    }
    let mut doc = Document::load_mem(data).ok()?;
    if doc.is_encrypted() {
        doc.decrypt("").ok()?;
    }
    let pages = doc.get_pages();
    let mut out = Content { xml: embedded(&doc), pages: pages.len(), ..Default::default() };
    if loops(&mut doc) {
        return Some(out);
    }
    for n in pages.keys().take(MAX_PAGES) {
        let mut page = Layout::default();
        // a page that fails does not cost the others
        let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pdf_extract::output_doc_page(&doc, &mut page, *n).is_ok())).unwrap_or(false);
        if !out.text.is_empty() {
            out.text.push('\u{c}');
        }
        if ok || !page.chars.is_empty() {
            out.text.push_str(&page.text());
        }
        if out.text.len() > MAX_CHARS {
            out.text.truncate(out.text.floor_char_boundary(MAX_CHARS));
            break;
        }
    }
    Some(out)
}

/// How large the packed streams of a file are together, without keeping them.
fn unpacked(data: &[u8]) -> u64 {
    let (mut sum, mut at) = (0, 0);
    let mut buf = vec![0; 64 * 1024];
    while let Some(i) = find(&data[at..], b"stream") {
        at += i + 6;
        let mut from = at;
        while matches!(data.get(from), Some(b'\r' | b'\n')) {
            from += 1;
        }
        // the first byte of zlib data
        if data.get(from).is_none_or(|b| b & 0x0f != 8) {
            continue;
        }
        let mut z = ZlibDecoder::new(&data[from..]);
        while let Ok(n) = z.read(&mut buf) {
            sum += n as u64;
            if n == 0 || sum > MAX_UNPACKED {
                break;
            }
        }
        if sum > MAX_UNPACKED {
            break;
        }
    }
    sum
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Files attached to the document, if they are XML.
fn embedded(doc: &Document) -> Vec<Vec<u8>> {
    let deref = |o: &'_ Object| doc.dereference(o).ok().map(|(_, o)| o.clone());
    let mut out = vec![];
    for o in doc.objects.values() {
        let Ok(d) = o.as_dict() else { continue };
        let Some(Object::Dictionary(ef)) = d.get(b"EF").ok().and_then(deref) else { continue };
        let Some(Object::Stream(s)) = ef.get(b"UF").or(ef.get(b"F")).ok().and_then(deref) else { continue };
        let content = if s.is_compressed() { s.decompressed_content().unwrap_or_default() } else { s.content };
        if out.iter().map(Vec::len).sum::<usize>() + content.len() <= MAX_XML && content.iter().take(200).any(|b| *b == b'<') && !out.contains(&content) && out.len() < 5 {
            out.push(content);
        }
    }
    out
}

/// Forms that contain themselves and page trees that go round in circles would never end.
fn loops(doc: &mut Document) -> bool {
    let children = |doc: &Document, d: &Dictionary| -> Vec<ObjectId> {
        let x = d.get(b"Resources").ok().and_then(|r| doc.dereference(r).ok()).and_then(|(_, r)| r.as_dict().ok()).and_then(|r| r.get(b"XObject").ok()).and_then(|x| doc.dereference(x).ok());
        x.and_then(|(_, x)| x.as_dict().ok()).into_iter().flat_map(|x| x.iter().filter_map(|(_, o)| o.as_reference().ok())).collect()
    };
    let mut forms = HashMap::new();
    let mut parents = HashMap::new();
    for (id, o) in &mut doc.objects {
        if let Object::Stream(s) = o
            && s.dict.get(b"Subtype").and_then(Object::as_name).is_ok_and(|n| n == b"Form")
        {
            // without resources of its own it uses those of the page, and could find itself there
            if !s.dict.has(b"Resources") {
                s.dict.set("Resources", Dictionary::new());
            }
            forms.insert(*id, vec![]);
        }
        if let Ok(p) = o.as_dict().and_then(|d| d.get(b"Parent")).and_then(Object::as_reference) {
            parents.insert(*id, p);
        }
    }
    for (id, c) in &mut forms {
        if let Some(Object::Stream(s)) = doc.objects.get(id) {
            *c = children(doc, &s.dict);
        }
    }
    for id in parents.keys() {
        let (mut at, mut steps) = (id, 0);
        while let Some(p) = parents.get(at) {
            (at, steps) = (p, steps + 1);
            if steps > 200 {
                return true;
            }
        }
    }
    // without anything to start from, or nested too deeply
    let mut done: HashSet<ObjectId> = HashSet::new();
    for _ in 0..30 {
        let ready: Vec<_> = forms.iter().filter(|(id, c)| !done.contains(*id) && c.iter().all(|c| done.contains(c) || !forms.contains_key(c))).map(|(id, _)| *id).collect();
        if ready.is_empty() {
            break;
        }
        done.extend(ready);
    }
    done.len() < forms.len()
}

/// Puts the characters of a page back into the lines they are seen in, so that an amount stays next to its label.
#[derive(Default)]
struct Layout {
    height: f64,
    chars: Vec<Char>,
}

struct Char {
    x: f64,
    y: f64,
    size: f64,
    end: f64,
    text: String,
}

impl Layout {
    fn text(mut self) -> String {
        self.chars.sort_by(|a, b| a.y.total_cmp(&b.y));
        let mut lines: Vec<Vec<Char>> = vec![];
        for c in self.chars {
            match lines.last_mut() {
                Some(l) if (c.y - l[0].y).abs() <= c.size.max(l[0].size) * 0.4 => l.push(c),
                _ => lines.push(vec![c]),
            }
        }
        let mut out = String::new();
        for mut l in lines {
            l.sort_by(|a, b| a.x.total_cmp(&b.x));
            let mut end = f64::MAX;
            for c in l {
                let gap = (c.x - end) / c.size;
                if gap > 1.2 {
                    out.push_str("  ");
                } else if gap > 0.15 && !out.ends_with(' ') {
                    out.push(' ');
                }
                out.push_str(&c.text);
                end = c.end;
            }
            out.truncate(out.trim_end().len());
            out.push('\n');
        }
        out
    }
}

impl OutputDev for Layout {
    fn begin_page(&mut self, _: u32, b: &MediaBox, _: Option<(f64, f64, f64, f64)>) -> Result<(), OutputError> {
        self.height = b.ury - b.lly;
        Ok(())
    }
    fn end_page(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn output_character(&mut self, t: &Transform, width: f64, _: f64, font_size: f64, text: &str) -> Result<(), OutputError> {
        let size = ((t.m11.hypot(t.m12)) * font_size).abs();
        let (x, y) = (t.m31, self.height - t.m32);
        if self.chars.len() < MAX_CHARS && size > 0.1 && x.is_finite() && y.is_finite() && size.is_finite() {
            self.chars.push(Char { x, y, size, end: x + width * size, text: text.chars().filter(|c| !c.is_control()).collect() });
        }
        Ok(())
    }
    fn begin_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_line(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use groschen_samples::{INVOICE_LINES, INVOICE_ZUGFERD, SCAN};
    use lopdf::{Stream, dictionary};

    #[test]
    fn labels_stay_next_to_their_amounts() {
        let c = read(INVOICE_ZUGFERD.to_vec()).unwrap();
        let lines: Vec<String> = INVOICE_LINES.iter().filter(|l| !l.is_empty()).map(|l| l.trim_start_matches(['=', '*']).replace('\t', "  ")).collect();
        assert_eq!(c.text.trim(), lines.join("\n"));
        assert_eq!((c.xml.len(), c.pages), (1, 1));
        assert_eq!(read(SCAN.to_vec()).unwrap().text.trim(), "");
    }

    fn with(build: impl Fn(&mut Document, ObjectId) -> Dictionary) -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        let pages = doc.new_object_id();
        let page = doc.new_object_id();
        let mut d = dictionary! { "Type" => "Page", "Parent" => pages, "MediaBox" => vec![0.into(), 0.into(), 100.into(), 100.into()] };
        d.extend(&build(&mut doc, pages));
        doc.objects.insert(page, Object::Dictionary(d));
        doc.objects.entry(pages).or_insert(Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 }));
        let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
        doc.trailer.set("Root", root);
        let mut out = vec![];
        doc.save_to(&mut out).unwrap();
        out
    }

    #[test]
    fn hostile_files_do_no_harm() {
        // 300 MB in 300 KB
        let bomb = with(|doc, _| {
            let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::best());
            let block = vec![b' '; 1 << 20];
            (0..300).for_each(|_| std::io::Write::write_all(&mut z, &block).unwrap());
            dictionary! { "Contents" => doc.add_object(Stream::new(dictionary! { "Filter" => "FlateDecode" }, z.finish().unwrap())) }
        });
        assert!(bomb.len() < 1_000_000);
        assert_eq!(read(bomb), None);
        // a form that shows itself, once by name and once through the page
        for own in [true, false] {
            let circle = with(|doc, _| {
                let form = doc.new_object_id();
                let res = dictionary! { "XObject" => dictionary! { "F" => form } };
                let mut d = dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), 9.into(), 9.into()] };
                if own {
                    d.set("Resources", res.clone());
                }
                doc.objects.insert(form, Object::Stream(Stream::new(d, b"/F Do".to_vec())));
                dictionary! { "Resources" => res, "Contents" => doc.add_object(Stream::new(dictionary! {}, b"/F Do".to_vec())) }
            });
            assert_eq!(read(circle).unwrap().text.trim(), "");
        }
        // pages that are their own parents
        let family = with(|doc, pages| {
            doc.objects.insert(pages, Object::Dictionary(dictionary! { "Type" => "Pages", "Parent" => pages, "Kids" => vec![pages.into()], "Count" => 1 }));
            dictionary! {}
        });
        read(family);
        let deep = with(|doc, _| dictionary! { "Contents" => doc.add_object(Stream::new(dictionary! {}, [b"[".repeat(200_000), b"<<".repeat(200_000), b"(".repeat(200_000)].concat())) });
        read(deep);
    }

    #[test]
    fn broken_files_do_no_harm() {
        let mut seed = 1u32;
        let mut next = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as usize
        };
        for _ in 0..400 {
            let mut d = INVOICE_ZUGFERD.to_vec();
            for _ in 0..1 + next() % 6 {
                let i = next() % d.len();
                d[i] = next() as u8;
            }
            if next() % 4 == 0 {
                d.truncate(next() % d.len());
            }
            read(d);
        }
        // None of them hangs: one that did would be counted for good. What another test is reading at this moment is
        // counted too, but not for longer than a file may take.
        let end = std::time::Instant::now() + TIME * 2;
        while STUCK.load(Ordering::Relaxed) > 0 && std::time::Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(STUCK.load(Ordering::Relaxed), 0);
    }
}
