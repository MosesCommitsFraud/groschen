//! The two weights of the one typeface. Only the letters that are used go into the file.

use super::file::{Id, PdfFile, string};
use rustybuzz::{Face, UnicodeBuffer, shape};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::io::{self, Write};
use subsetter::GlyphRemapper;

static REGULAR: &[u8] = include_bytes!("../../fonts/IBMPlexSans-Regular.ttf");
static BOLD: &[u8] = include_bytes!("../../fonts/IBMPlexSans-SemiBold.ttf");

pub struct Font {
    face: Face<'static>,
    data: &'static [u8],
    name: &'static str,
    used: RefCell<Used>,
}

#[derive(Default)]
struct Used {
    glyphs: GlyphRemapper,
    /// By the new number: how wide, and which text it stands for.
    about: BTreeMap<u16, (f32, String)>,
    widths: HashMap<String, f32>,
}

impl Font {
    fn new(data: &'static [u8], name: &'static str) -> Self {
        Self { face: Face::from_slice(data, 0).expect("the font in here"), data, name, used: Default::default() }
    }

    pub fn both() -> [Font; 2] {
        [Font::new(REGULAR, "GROSCH+IBMPlexSans"), Font::new(BOLD, "GROSCH+IBMPlexSans-SemiBold")]
    }

    fn em(&self) -> f32 {
        self.face.units_per_em() as f32
    }

    fn lay(&self, text: &str) -> rustybuzz::GlyphBuffer {
        let mut b = UnicodeBuffer::new();
        b.push_str(text);
        b.set_direction(rustybuzz::Direction::LeftToRight);
        shape(&self.face, &[], b)
    }

    /// For size 1.
    pub fn width(&self, text: &str) -> f32 {
        if let Some(w) = self.used.borrow().widths.get(text) {
            return *w;
        }
        let w = self.lay(text).glyph_positions().iter().map(|p| p.x_advance as f32).sum::<f32>() / self.em();
        // words come again, whole lines do not
        if text.len() < 32 {
            self.used.borrow_mut().widths.insert(text.into(), w);
        }
        w
    }

    /// The text as an operand for TJ: glyphs, and between them by how much they move closer.
    pub fn show(&self, text: &str) -> String {
        let b = self.lay(text);
        let (infos, places) = (b.glyph_infos(), b.glyph_positions());
        let mut used = self.used.borrow_mut();
        let (mut out, mut open) = (String::from("["), false);
        for (i, (g, p)) in infos.iter().zip(places).enumerate() {
            let natural = self.face.glyph_hor_advance(rustybuzz::ttf_parser::GlyphId(g.glyph_id as u16)).unwrap_or(0) as f32 / self.em() * 1000.0;
            let new = used.glyphs.remap(g.glyph_id as u16);
            let end = infos[i + 1..].iter().map(|n| n.cluster as usize).find(|c| *c > g.cluster as usize).unwrap_or(text.len());
            used.about.entry(new).or_insert_with(|| (natural, text[g.cluster as usize..end].into()));
            if !open {
                out.push('<');
                open = true;
            }
            out.push_str(&format!("{new:04X}"));
            let closer = natural - p.x_advance as f32 / self.em() * 1000.0;
            if closer.abs() > 0.5 {
                out.push_str(&format!(">{}", closer.round()));
                open = false;
            }
        }
        out.push_str(if open { ">]" } else { "]" });
        out
    }

    pub fn write<W: Write>(&self, f: &mut PdfFile<W>, id: Id) -> Result<(), crate::ExportError> {
        let used = self.used.borrow();
        let program = subsetter::subset(self.data, 0, &used.glyphs).map_err(|e| crate::ExportError::Failed(format!("Schrift: {e}")))?;
        let [cid, about, file, unicode] = [(); 4].map(|_| f.reserve());
        let name = self.name;
        f.object(id, format!("<</Type/Font/Subtype/Type0/BaseFont/{name}/Encoding/Identity-H/DescendantFonts[{cid} 0 R]/ToUnicode {unicode} 0 R>>").as_bytes())?;
        let widths: String = used.about.iter().map(|(g, (w, _))| format!("{g}[{}]", super::file::num(*w))).collect();
        f.object(cid, format!("<</Type/Font/Subtype/CIDFontType2/BaseFont/{name}/CIDSystemInfo<</Registry(Adobe)/Ordering(Identity)/Supplement 0>>/FontDescriptor {about} 0 R/CIDToGIDMap/Identity/DW 600/W[{widths}]>>").as_bytes())?;
        let (b, scale) = (self.face.global_bounding_box(), 1000.0 / self.em());
        let s = |v: i16| (v as f32 * scale).round();
        let weight = if self.data.as_ptr() == BOLD.as_ptr() { 120 } else { 80 };
        f.object(about, format!("<</Type/FontDescriptor/FontName/{name}/Flags 4/FontBBox[{} {} {} {}]/ItalicAngle 0/Ascent {}/Descent {}/CapHeight {}/StemV {weight}/FontFile2 {file} 0 R>>", s(b.x_min), s(b.y_min), s(b.x_max), s(b.y_max), s(self.face.ascender()), s(self.face.descender()), s(self.face.capital_height().unwrap_or(698))).as_bytes())?;
        f.packed(file, &format!("/Length1 {}", program.len()), &program)?;
        f.packed(unicode, "", self.to_unicode(&used).as_bytes())?;
        Ok(())
    }

    /// So that text can be searched and copied.
    fn to_unicode(&self, used: &Used) -> String {
        // laid out as everybody does it: some readers know it only like this
        let mut m = String::from(
            "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo\n<< /Registry (Adobe)\n/Ordering (UCS)\n/Supplement 0\n>> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
        );
        for part in used.about.iter().collect::<Vec<_>>().chunks(100) {
            m.push_str(&format!("{} beginbfchar\n", part.len()));
            for (g, (_, t)) in part {
                m.push_str(&format!("<{g:04X}> {}\n", string(t).replace("FEFF", "")));
            }
            m.push_str("endbfchar\n");
        }
        m.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
        m
    }
}

pub fn write_info<W: Write>(f: &mut PdfFile<W>, id: Id, title: &str, company: &str) -> io::Result<()> {
    let now = chrono::Local::now().format("%Y%m%d%H%M%S%z").to_string();
    let (time, zone) = now.split_at(14);
    f.object(id, format!("<</Title{}/Author{}/Producer(Groschen)/CreationDate(D:{time}{}'{}')>>", string(title), string(company), &zone[..3], &zone[3..]).as_bytes())
}
