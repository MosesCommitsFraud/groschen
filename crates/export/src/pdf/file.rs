//! Writes a PDF piece by piece: an object is on disk as soon as it is finished, only its place is remembered.

use flate2::Compression;
use flate2::write::ZlibEncoder;
use std::io::{self, Write};

pub type Id = u32;

pub struct PdfFile<'a, W: Write> {
    out: &'a mut W,
    at: u64,
    /// Where object n + 1 begins; 0 = not written yet.
    places: Vec<u64>,
}

impl<'a, W: Write> PdfFile<'a, W> {
    pub fn new(out: &'a mut W) -> io::Result<Self> {
        let mut f = Self { out, at: 0, places: vec![] };
        // the second line tells programs that the file is not text
        f.put(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n")?;
        Ok(f)
    }

    fn put(&mut self, b: &[u8]) -> io::Result<()> {
        self.at += b.len() as u64;
        self.out.write_all(b)
    }

    /// A number for an object that is written later.
    pub fn reserve(&mut self) -> Id {
        self.places.push(0);
        self.places.len() as Id
    }

    fn begin(&mut self, id: Id) -> io::Result<()> {
        debug_assert_eq!(self.places[id as usize - 1], 0, "object {id} written twice");
        self.places[id as usize - 1] = self.at;
        self.put(format!("{id} 0 obj\n").as_bytes())
    }

    pub fn object(&mut self, id: Id, body: &[u8]) -> io::Result<()> {
        self.begin(id)?;
        self.put(body)?;
        self.put(b"\nendobj\n")
    }

    /// `dict` without brackets and length. The data is taken as it is.
    pub fn stream(&mut self, id: Id, dict: &[u8], data: &[u8]) -> io::Result<()> {
        self.begin(id)?;
        self.put(b"<<")?;
        self.put(dict)?;
        self.put(format!("/Length {}>>\nstream\n", data.len()).as_bytes())?;
        self.put(data)?;
        self.put(b"\nendstream\nendobj\n")
    }

    pub fn packed(&mut self, id: Id, dict: &str, data: &[u8]) -> io::Result<()> {
        self.stream(id, format!("{dict}/Filter/FlateDecode").as_bytes(), &deflate(data))
    }

    pub fn finish(mut self, root: Id, info: Id) -> io::Result<()> {
        // a number nobody used still needs a line
        let start = self.at;
        let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", self.places.len() + 1);
        for p in &self.places {
            table.push_str(&if *p == 0 { "0000000000 65535 f \n".into() } else { format!("{p:010} 00000 n \n") });
        }
        table.push_str(&format!("trailer\n<</Size {}/Root {root} 0 R/Info {info} 0 R>>\nstartxref\n{start}\n%%EOF\n", self.places.len() + 1));
        self.put(table.as_bytes())?;
        self.out.flush()
    }
}

pub fn deflate(data: &[u8]) -> Vec<u8> {
    let mut e = ZlibEncoder::new(Vec::with_capacity(data.len() / 3), Compression::default());
    e.write_all(data).expect("memory");
    e.finish().expect("memory")
}

/// Text for titles and bookmarks.
pub fn string(s: &str) -> String {
    let mut out = String::from("<FEFF");
    for u in s.encode_utf16() {
        out.push_str(&format!("{u:04X}"));
    }
    out.push('>');
    out
}

/// Short and without exponent.
pub fn num(v: f32) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" || s.is_empty() { "0".into() } else { s.into() }
}
