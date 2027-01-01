//! Pages that fill up from the top, and tables that run on over them.

use super::canvas::{Canvas, Style, width, wrap};
use super::font::Font;

pub const BODY: Style = Style::new(8.5);
pub const SMALL: Style = Style::new(7.5).soft();
const LEADING: f32 = 11.0;
const PAD: f32 = 4.5;
/// Between columns.
const GAP: f32 = 12.0;
const HAIR: f32 = 0.82;

pub struct Col {
    pub title: &'static str,
    pub w: f32,
    pub right: bool,
}

pub const fn left(title: &'static str, w: f32) -> Col {
    Col { title, w, right: false }
}

pub const fn right(title: &'static str, w: f32) -> Col {
    Col { title, w, right: true }
}

/// The lines of one field of a table.
#[derive(Default, Clone)]
pub struct Cell(Vec<(String, Style, usize)>);

impl Cell {
    pub fn line(self, text: impl Into<String>, s: Style) -> Self {
        self.lines(text, s, 2)
    }

    /// For what has to be there in full.
    pub fn lines(mut self, text: impl Into<String>, s: Style, most: usize) -> Self {
        let text = text.into();
        if !text.trim().is_empty() {
            self.0.push((text, s, most));
        }
        self
    }
}

pub fn cell(text: impl Into<String>) -> Cell {
    Cell::default().line(text, BODY)
}

pub fn bold(text: impl Into<String>) -> Cell {
    Cell::default().line(text, BODY.bold())
}

pub struct Flow<'f> {
    pub fonts: &'f [Font; 2],
    pub pages: Vec<Canvas<'f>>,
    size: (f32, f32),
    pub left: f32,
    pub right: f32,
    top: f32,
    bottom: f32,
    pub y: f32,
}

impl<'f> Flow<'f> {
    pub fn new(fonts: &'f [Font; 2], size: (f32, f32), side: f32, top: f32, bottom: f32) -> Self {
        Self { fonts, pages: vec![Canvas::new(fonts, size.0, size.1)], size, left: side, right: size.0 - side, top, bottom: size.1 - bottom, y: top }
    }

    pub fn page(&mut self) -> &mut Canvas<'f> {
        self.pages.last_mut().expect("there is always one")
    }

    pub fn break_page(&mut self) {
        self.pages.push(Canvas::new(self.fonts, self.size.0, self.size.1));
        self.y = self.top;
    }

    pub fn room(&self) -> f32 {
        self.bottom - self.y
    }

    /// Goes to a new page if there is less room than this, unless the page is still empty.
    pub fn need(&mut self, h: f32) {
        if self.room() < h && self.y > self.top {
            self.break_page();
        }
    }

    pub fn heading(&mut self, text: &str, s: Style) {
        self.y += s.size;
        let (x, y) = (self.left, self.y);
        self.page().text(x, y, text, s);
    }

    /// A paragraph over the whole width.
    pub fn paragraph(&mut self, text: &str, s: Style) {
        for l in wrap(self.fonts, text, s, self.right - self.left, 6) {
            self.need(LEADING);
            self.y += LEADING;
            let (x, y) = (self.left, self.y);
            self.page().text(x, y, &l, s);
        }
    }
}

/// A table at a place on the page. Its columns keep their places over all pages.
pub struct Table<'c> {
    cols: &'c [Col],
    x: f32,
    header: bool,
}

impl<'c> Table<'c> {
    pub fn new(cols: &'c [Col], x: f32) -> Self {
        Self { cols, x, header: true }
    }

    pub fn width(&self) -> f32 {
        self.cols.iter().map(|c| c.w).sum()
    }

    fn head(&self, f: &mut Flow) {
        let (mut x, end) = (self.x, self.x + self.width());
        f.y += LEADING;
        let y = f.y;
        for (i, c) in self.cols.iter().enumerate() {
            let edge = self.edge(i, x);
            if c.right { f.page().text_right(edge, y, c.title, SMALL) } else { f.page().text(x, y, c.title, SMALL) }
            x += c.w;
        }
        f.y += PAD;
        let y = f.y;
        f.page().line(self.x, end, y, 0.75, 0.25);
    }

    /// The right edge of the text in a column; only the last one reaches the edge of the table.
    fn edge(&self, i: usize, x: f32) -> f32 {
        x + self.cols[i].w - if i + 1 == self.cols.len() { 0.0 } else { GAP }
    }

    /// Draws the head before the first row and again on every page. `keep` is room wanted for what follows.
    pub fn row(&mut self, f: &mut Flow, cells: &[Cell], link: Option<usize>, line: bool, keep: f32) {
        let set: Vec<Vec<(String, Style)>> = cells
            .iter()
            .zip(self.cols)
            .enumerate()
            .map(|(i, (cell, c))| {
                let room = self.edge(i, 0.0).max(8.0);
                debug_assert!(c.w > 0.0);
                cell.0.iter().flat_map(|(t, s, most)| wrap(f.fonts, t, *s, room, *most).into_iter().map(|l| (l, *s))).collect()
            })
            .collect();
        let lines = set.iter().map(Vec::len).max().unwrap_or(0).max(1) as f32;
        let h = lines * LEADING + PAD;
        if f.room() < h + keep + if self.header { LEADING + PAD } else { 0.0 } && f.y > f.top {
            f.break_page();
            self.header = true;
        }
        if std::mem::take(&mut self.header) {
            self.head(f);
        }
        let (top, mut x) = (f.y, self.x);
        for (i, lines) in set.iter().enumerate() {
            let edge = self.edge(i, x);
            for (n, (t, s)) in lines.iter().enumerate() {
                let y = top + LEADING * (n as f32 + 1.0);
                if self.cols[i].right { f.page().text_right(edge, y, t, *s) } else { f.page().text(x, y, t, *s) }
            }
            x += self.cols[i].w;
        }
        f.y = top + h;
        let (x1, x2, y) = (self.x, self.x + self.width(), f.y);
        if line {
            f.page().line(x1, x2, y, 0.4, HAIR);
        }
        if let Some(n) = link {
            f.page().links.push(([x1, top, x2, y], n));
        }
    }

    /// A last row that is set off.
    pub fn total(&mut self, f: &mut Flow, cells: &[Cell]) {
        let (x1, x2) = (self.x, self.x + self.width());
        // over the hairline of the row before
        let y = f.y;
        if !self.header {
            f.page().line(x1, x2, y, 0.75, 0.25);
        }
        self.row(f, cells, None, false, 0.0);
    }

    /// How high a row with one line in every cell is.
    pub const fn plain() -> f32 {
        LEADING + PAD
    }
}

/// Pairs of a label and a value below each other, the values in one line.
pub fn pairs(f: &mut Flow, list: &[(String, String)], x: f32, room: f32) {
    let label = list.iter().map(|(l, _)| width(f.fonts, l, BODY)).fold(0.0, f32::max).min(room * 0.45) + GAP;
    for (l, v) in list {
        let lines = wrap(f.fonts, v, BODY, room - label, 12);
        f.need(LEADING * lines.len().max(1) as f32);
        let short = wrap(f.fonts, l, BODY, label - GAP, 1).join("");
        let y = f.y + LEADING;
        f.page().text(x, y, &short, BODY.soft());
        for (n, v) in lines.iter().enumerate() {
            f.page().text(x + label, y + LEADING * n as f32, v, BODY);
        }
        f.y += LEADING * lines.len().max(1) as f32 + 1.5;
    }
}
