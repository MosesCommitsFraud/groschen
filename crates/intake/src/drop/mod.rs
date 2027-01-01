//! What is dragged onto the window or pasted, on Windows. Mail programs do not hand over files but descriptions of
//! files and a stream for each, which nobody reads unless asked to: a list of `FILEDESCRIPTOR`s and the contents by
//! number.

#[cfg(windows)]
mod com;
#[cfg(windows)]
pub use com::{Event, pasted, take_over};

/// One of the files another program would hand over.
#[derive(Debug, Clone, PartialEq)]
pub struct Described {
    /// Its number, by which the content is asked for.
    pub index: usize,
    pub name: String,
    /// If the program says so.
    pub size: Option<u64>,
}

const HEAD: usize = 4;
/// Everything before the name.
const FIXED: usize = 72;
const NAME: usize = 260;
const FD_ATTRIBUTES: u32 = 0x4;
const FD_FILESIZE: u32 = 0x40;
const DIRECTORY: u32 = 0x10;

/// A `FILEGROUPDESCRIPTOR`; `wide`: the W one, whose names are UTF-16. Folders are left out. Another program wrote it, so
/// nothing in it is relied on.
pub fn described(data: &[u8], wide: bool) -> Vec<Described> {
    let u32_at = |at: usize| data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let one = FIXED + NAME * if wide { 2 } else { 1 };
    let count = u32_at(0).unwrap_or(0) as usize;
    let mut out = vec![];
    for index in 0..count.min(data.len().saturating_sub(HEAD) / one) {
        let at = HEAD + index * one;
        let (Some(flags), Some(attributes)) = (u32_at(at), u32_at(at + 36)) else { break };
        if flags & FD_ATTRIBUTES != 0 && attributes & DIRECTORY != 0 {
            continue;
        }
        let size = (flags & FD_FILESIZE != 0).then(|| (u32_at(at + 64).unwrap_or(0) as u64) << 32 | u32_at(at + 68).unwrap_or(0) as u64);
        let raw = &data[at + FIXED..at + one];
        let name = if wide {
            let units: Vec<u16> = raw.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes([b[0], b[1]])).take_while(|u| *u != 0).collect();
            String::from_utf16_lossy(&units)
        } else {
            // the old form knows only the characters of one region, here the western European one
            raw.iter().take_while(|b| **b != 0).map(|b| *b as char).collect()
        };
        // files from a dragged folder say where in it they were
        let name = name.rsplit(['\\', '/']).next().unwrap_or("").trim().to_string();
        out.push(Described { index, name: if name.is_empty() { format!("Datei {}", index + 1) } else { name }, size });
    }
    out
}

/// A `CF_DIB`, which is a BMP file without its first bytes, as PNG.
pub fn picture_of(dib: &[u8]) -> Option<Vec<u8>> {
    let d = image::codecs::bmp::BmpDecoder::new_without_file_header(std::io::Cursor::new(dib)).ok()?;
    // some programs leave the alpha of every point at zero
    let i = image::DynamicImage::from_decoder(d).ok()?.into_rgb8();
    let mut out = std::io::Cursor::new(vec![]);
    i.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// As a mail program writes it.
    pub fn group(files: &[(&str, Option<u64>, bool)], wide: bool) -> Vec<u8> {
        let mut out = (files.len() as u32).to_le_bytes().to_vec();
        for (name, size, folder) in files {
            let flags = if size.is_some() { FD_FILESIZE } else { 0 } | if *folder { FD_ATTRIBUTES } else { 0 };
            out.extend(flags.to_le_bytes());
            out.extend([0; 32]);
            out.extend((if *folder { DIRECTORY } else { 0 }).to_le_bytes());
            out.extend([0; 24]);
            let s = size.unwrap_or(0);
            out.extend(((s >> 32) as u32).to_le_bytes());
            out.extend((s as u32).to_le_bytes());
            let mut n: Vec<u8> = if wide { name.encode_utf16().flat_map(u16::to_le_bytes).collect() } else { name.chars().map(|c| c as u8).collect() };
            n.resize(NAME * if wide { 2 } else { 1 }, 0);
            out.extend(n);
        }
        out
    }

    #[test]
    fn descriptions_are_read() {
        let d = described(&group(&[("Rechnung März.pdf", Some(5 << 32 | 7), false), ("Fotos", None, true), ("Fotos\\Taxi.jpg", None, false)], true), true);
        assert_eq!(d, [Described { index: 0, name: "Rechnung März.pdf".into(), size: Some(5 << 32 | 7) }, Described { index: 2, name: "Taxi.jpg".into(), size: None }]);
        assert_eq!(described(&group(&[("Hotel Übersee.pdf", None, false)], false), false)[0].name, "Hotel Übersee.pdf");
    }

    #[test]
    fn lies_about_the_length_do_no_harm() {
        let mut g = group(&[("a.pdf", None, false)], true);
        g[0] = 200;
        assert_eq!(described(&g, true).len(), 1);
        g.truncate(300);
        assert!(described(&g, true).is_empty() && described(&[], true).is_empty() && described(&[1, 0, 0], false).is_empty());
        // a name that fills its field has no end
        let long = "x".repeat(NAME);
        assert_eq!(described(&group(&[(&long, None, false)], true), true)[0].name, long);
    }

    #[test]
    fn pictures_from_the_clipboard() {
        let mut dib = vec![];
        for v in [40u32, 2, 1, 1 | 24 << 16, 0, 8, 0, 0, 0, 0] {
            dib.extend(v.to_le_bytes());
        }
        dib.extend([0, 0, 255, 255, 0, 0, 0, 0]);
        let i = image::load_from_memory(&picture_of(&dib).unwrap()).unwrap().into_rgb8();
        assert_eq!((i.get_pixel(0, 0).0, i.get_pixel(1, 0).0), ([255, 0, 0], [0, 0, 255]));
        assert!(picture_of(b"nothing").is_none());
    }
}
