//! "Spesenabrechnung": tables first, then every receipt with its number on top.

mod canvas;
mod embed;
mod file;
mod font;
mod invoice;
mod overview;
mod table;

use crate::book::{Book, Row};
use crate::{ExportError, Files, OnProgress, Progress, Report};
use canvas::{Canvas, SOFT, Style, wrap};
use embed::{Mark, Sheet};
use file::{Id, PdfFile, num};
use font::Font;
use groschen_model::{FileRef, format};
use std::io::Write;

/// Width and height in points.
pub const A4: (f32, f32) = (595.28, 841.89);
const SIDE: f32 = 34.0;
/// Where the picture may begin and end.
const TOP: f32 = 48.0;
const BOTTOM: f32 = 36.0;
/// Pictures are not blown up further than this, in points for a pixel: a small one stays small and sharp.
const LARGEST: f32 = 72.0 / 110.0;
/// A till receipt longer than this many times its width is laid side by side in columns.
const LONG: f32 = 3.4;

struct Writer<'a, W: Write> {
    f: PdfFile<'a, W>,
    fonts: &'a [Font; 2],
    font_ids: [Id; 2],
    tree: Id,
    /// Of the receipts, in order, with the object for the line at the bottom and the size.
    pages: Vec<Placed>,
}

struct Placed {
    page: Id,
    footer: Id,
    w: f32,
    h: f32,
}

pub fn write<W: Write>(book: &Book, files: &dyn Files, out: &mut W, progress: OnProgress) -> Result<Report, ExportError> {
    let fonts = Font::both();
    let mut f = PdfFile::new(out)?;
    let (font_ids, tree) = ([f.reserve(), f.reserve()], f.reserve());
    let mut w = Writer { f, fonts: &fonts, font_ids, tree, pages: vec![] };
    let mut report = Report { receipts: book.rows.len(), ..Default::default() };
    // the first page of every receipt
    let mut first: Vec<Option<Id>> = vec![];
    for (i, row) in book.rows.iter().enumerate() {
        if !progress(Progress { done: i, total: book.rows.len() }) {
            return Err(ExportError::Cancelled);
        }
        let before = w.pages.len();
        for file in &row.receipt.files {
            w.file(row, file, files, before, &mut report)?;
        }
        first.push(w.pages.get(before).map(|p| p.page));
    }
    w.finish(book, first)?;
    progress(Progress { done: book.rows.len(), total: book.rows.len() });
    Ok(report)
}

impl<W: Write> Writer<'_, W> {
    fn file(&mut self, row: &Row, file: &FileRef, files: &dyn Files, before: usize, report: &mut Report) -> Result<(), ExportError> {
        let mut shown = false;
        let original = files.load(&file.id);
        if let Ok(data) = &original {
            if file.is_pdf() {
                if let Some((sheets, count)) = embed::pages(&mut self.f, data)? {
                    for s in &sheets {
                        self.sheet(row, s, before)?;
                    }
                    if count > sheets.len() {
                        self.note(row, before, &file.name, &format!("Die Datei hat {count} Seiten, hier sind die ersten {}.", sheets.len()))?;
                    }
                    shown = true;
                }
            } else if matches!(file.kind.as_str(), "text/xml" | "application/xml") {
                if let Some(s) = invoice::read(data) {
                    for c in invoice::lay(self.fonts, &s, A4, SIDE, TOP + 10.0, BOTTOM + 8.0).pages {
                        self.canvas(row, c, before)?;
                    }
                    shown = true;
                }
            } else if let Some(s) = embed::picture(&mut self.f, data)? {
                self.sheet(row, &s, before)?;
                shown = true;
            }
        }
        if !shown {
            // what the device made of it, such as for HEIC
            for p in &file.pages {
                if let Ok(data) = files.load(&p.id)
                    && let Some(s) = embed::picture(&mut self.f, &data)?
                {
                    self.sheet(row, &s, before)?;
                    shown = true;
                }
            }
        }
        if !shown {
            report.missing.push(format!("Nr. {}: {}", row.number, file.name));
            let why = match original {
                Ok(_) => "Diese Datei lässt sich hier nicht darstellen.".into(),
                Err(e) if e.trim().is_empty() => "Diese Datei fehlt.".into(),
                Err(e) => format!("Diese Datei fehlt: {e}"),
            };
            self.note(row, before, &file.name, &why)?;
        }
        Ok(())
    }

    /// A page that only says something.
    fn note(&mut self, row: &Row, before: usize, name: &str, text: &str) -> Result<(), ExportError> {
        let mut c = Canvas::new(self.fonts, A4.0, A4.1);
        let mut y = TOP + 40.0;
        for (t, s) in [(name, Style::new(11.0).bold()), (text, Style::new(10.0))] {
            for l in wrap(self.fonts, t, s, A4.0 - 2.0 * SIDE, 4) {
                c.text(SIDE, y, &l, s);
                y += 15.0;
            }
            y += 3.0;
        }
        self.canvas(row, c, before)
    }

    /// The line on top: number, what, who, when and how much.
    fn header(&self, row: &Row, c: &mut Canvas, before: usize) {
        let r = row.receipt;
        let (y, edge) = (30.0, c.w - SIDE);
        let (strong, plain) = (Style::new(9.5).bold(), Style::new(9.0).soft());
        let amount = r.fields.gross.map(|g| format::money(g, r.currency())).unwrap_or_default();
        c.text_right(edge, y, &amount, strong);
        let number = row.number.to_string();
        c.text(SIDE, y, &number, strong);
        let x = SIDE + c.width(&number, strong).max(14.0) + 8.0;
        let room = edge - c.width(&amount, strong) - 16.0;
        let title = if r.fields.merchant.is_empty() { r.title() } else { &r.fields.merchant };
        let sheet = self.pages.len() - before + 1;
        let more = [row.person.clone(), r.fields.date.map(format::date).unwrap_or_default(), if sheet > 1 { format!("Blatt {sheet}") } else { String::new() }].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
        let title = wrap(self.fonts, title, strong, (room - x) * 0.55, 1).join("");
        c.text(x, y, &title, strong);
        let x = x + c.width(&title, strong) + 10.0;
        let more = wrap(self.fonts, &more, plain, (room - x).max(20.0), 1).join("");
        c.text(x, y, &more, plain);
        c.line(SIDE, edge, 37.0, 0.5, 0.75);
    }

    fn canvas(&mut self, row: &Row, mut c: Canvas, before: usize) -> Result<(), ExportError> {
        self.header(row, &mut c, before);
        self.place(c.w, c.h, &c.content, "")
    }

    fn sheet(&mut self, row: &Row, s: &Sheet, before: usize) -> Result<(), ExportError> {
        let most = if s.picture { LARGEST } else { 1.0 };
        let scale = |w: f32, h: f32| ((w - 2.0 * SIDE) / s.w).min((h - TOP - BOTTOM) / s.h).min(most);
        // on its side only if it can be read better there
        let (w, h) = if scale(A4.1, A4.0) > scale(A4.0, A4.1) * 1.1 { (A4.1, A4.0) } else { A4 };
        let mut c = Canvas::new(self.fonts, w, h);
        self.header(row, &mut c, before);
        let (room_w, room_h) = (w - 2.0 * SIDE, h - TOP - BOTTOM);
        if s.picture && s.h > s.w * LONG {
            self.columns(&mut c, s, room_w, room_h);
        } else {
            let scale = scale(w, h);
            c.content.push_str(&embed::draw(s, (w - s.w * scale) / 2.0, h - TOP - s.h * scale, scale));
        }
        self.place(w, h, &c.content, &embed::resources(s))
    }

    /// A long strip in pieces next to each other. Every piece repeats the end of the one before, so that no line is
    /// lost at the cut.
    fn columns(&self, c: &mut Canvas, s: &Sheet, room_w: f32, room_h: f32) {
        const GAP: f32 = 14.0;
        const AGAIN: f32 = 0.04;
        let size = |n: f32| {
            let part = s.h * (1.0 + AGAIN * (n - 1.0)) / n;
            (((room_w - GAP * (n - 1.0)) / (n * s.w)).min(room_h / part).min(LARGEST), part)
        };
        let n = [1.0f32, 2.0, 3.0, 4.0].into_iter().reduce(|a, b| if size(b).0 > size(a).0 * 1.1 { b } else { a }).unwrap_or(1.0);
        let (scale, part) = size(n);
        let (w, step) = (s.w * scale, (part - s.h * AGAIN) * scale);
        let left = (c.w - w * n - GAP * (n - 1.0)) / 2.0;
        let top = c.h - TOP;
        for i in 0..n as usize {
            let x = left + i as f32 * (w + GAP);
            c.content.push_str(&format!("q {} {} {} {} re W n\n", num(x), num(top - part * scale), num(w), num(part * scale)));
            c.content.push_str(&embed::draw(s, x, top - s.h * scale + i as f32 * step, scale));
            c.content.push_str("Q\n");
        }
    }

    fn place(&mut self, w: f32, h: f32, content: &str, objects: &str) -> Result<(), ExportError> {
        let (page, footer) = (self.f.reserve(), self.f.reserve());
        self.page(page, footer, (w, h), content, objects, "")?;
        self.pages.push(Placed { page, footer, w, h });
        Ok(())
    }

    fn page(&mut self, page: Id, footer: Id, (w, h): (f32, f32), content: &str, objects: &str, annotations: &str) -> Result<(), ExportError> {
        let body = self.f.reserve();
        self.f.packed(body, "", content.as_bytes())?;
        let [f0, f1] = self.font_ids;
        let objects = if objects.is_empty() { String::new() } else { format!("/XObject<<{objects}>>") };
        let annotations = if annotations.is_empty() { String::new() } else { format!("/Annots[{annotations}]") };
        let o = format!("<</Type/Page/Parent {} 0 R/MediaBox[0 0 {} {}]/Contents[{body} 0 R {footer} 0 R]/Resources<</Font<</F0 {f0} 0 R/F1 {f1} 0 R>>{objects}>>{annotations}>>", self.tree, num(w), num(h));
        Ok(self.f.object(page, o.as_bytes())?)
    }

    /// Now the numbers of all pages are known: the tables that stand first, the lines at the bottom, and the rest.
    fn finish(mut self, book: &Book, first: Vec<Option<Id>>) -> Result<(), ExportError> {
        let fonts = self.fonts;
        let overview = overview::lay(fonts, book);
        let mut front = vec![];
        for c in &overview.flow.pages {
            let (page, footer) = (self.f.reserve(), self.f.reserve());
            let links: String = c
                .links
                .iter()
                .filter_map(|([l, t, r, b], n)| Some(format!("<</Type/Annot/Subtype/Link/Border[0 0 0]/Rect[{} {} {} {}]/Dest[{} 0 R/Fit]>>", num(*l), num(c.h - b), num(*r), num(c.h - t), (*first.get(n - 1)?)?)))
                .collect();
            self.page(page, footer, (c.w, c.h), &c.content, "", &links)?;
            front.push(Placed { page, footer, w: c.w, h: c.h });
        }
        let mut marks: Vec<Mark> = overview.chapters.iter().map(|(t, p)| Mark { title: (*t).into(), page: front[*p].page, children: vec![] }).collect();
        if let Some(m) = marks.iter_mut().find(|m| m.title == "Belege") {
            let table = m.page;
            m.children = book
                .rows
                .iter()
                .zip(&first)
                .map(|(r, p)| {
                    let amount = r.receipt.fields.gross.map(|g| format!(", {}", format::money(g, r.receipt.currency()))).unwrap_or_default();
                    Mark { title: format!("{}  {}{amount}", r.number, r.receipt.title()), page: p.unwrap_or(table), children: vec![] }
                })
                .collect();
        }
        front.append(&mut self.pages);
        let left = [book.title.to_string(), book.subtitle()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
        for (i, p) in front.iter().enumerate() {
            let mut c = Canvas::new(fonts, p.w, p.h);
            let (s, side) = (Style { gray: SOFT, ..Style::new(7.5) }, if i < overview.flow.pages.len() { overview.flow.left } else { SIDE });
            let page = format!("Seite {} von {}", i + 1, front.len());
            c.text_right(p.w - side, p.h - 20.0, &page, s);
            let room = p.w - 2.0 * side - c.width(&page, s) - 20.0;
            c.text(side, p.h - 20.0, &wrap(fonts, &left, s, room, 1).join(""), s);
            self.f.stream(p.footer, b"", c.content.as_bytes())?;
        }
        for (font, id) in fonts.iter().zip(self.font_ids) {
            font.write(&mut self.f, id)?;
        }
        let kids: String = front.iter().map(|p| format!("{} 0 R ", p.page)).collect();
        self.f.object(self.tree, format!("<</Type/Pages/Kids[{kids}]/Count {}>>", front.len()).as_bytes())?;
        let outline = embed::outline(&mut self.f, &marks)?;
        let (root, info) = (self.f.reserve(), self.f.reserve());
        self.f.object(root, format!("<</Type/Catalog/Pages {} 0 R/Outlines {outline} 0 R/Lang(de-DE)/ViewerPreferences<</DisplayDocTitle true>>>>", self.tree).as_bytes())?;
        let title = [book.title, book.selection.period.trim()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
        font::write_info(&mut self.f, info, &title, book.selection.company.trim())?;
        Ok(self.f.finish(root, info)?)
    }
}
