//! Makes files of a receipt out of what a computer hands over.

pub mod drop;
pub mod invoice;
mod lines;
mod pdf;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;

#[cfg(target_os = "macos")]
use mac as system;
#[cfg(windows)]
use win as system;
#[cfg(not(any(windows, target_os = "macos")))]
mod system {
    pub fn recognise(_: &[u8]) -> Option<Vec<super::lines::Word>> {
        None
    }
    pub fn to_jpeg(_: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

use groschen_client::{NewFile, is_receipt_file, kind_of};
use groschen_model::rules::MAX_FILE;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Something handed over that may become a file of a receipt.
#[derive(Clone, PartialEq)]
pub enum Incoming {
    Path(PathBuf),
    /// Never was a file here: from a mail program, or the clipboard.
    Data { name: String, data: Vec<u8> },
}

impl std::fmt::Debug for Incoming {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Path(p) => write!(f, "{p:?}"),
            Self::Data { name, data } => write!(f, "{name:?} ({} bytes)", data.len()),
        }
    }
}

/// Reads, checks and converts one file. Takes a while: not on the thread that draws. The error is for the person.
pub fn prepare(i: Incoming) -> Result<NewFile, String> {
    let (name, data) = match i {
        Incoming::Data { name, data } => (name, data),
        Incoming::Path(p) => {
            let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let m = std::fs::metadata(&p).map_err(|_| format!("„{name}“ lässt sich nicht öffnen."))?;
            if m.is_dir() {
                return Err(format!("„{name}“ ist ein Ordner. Bitte die Belege darin auswählen."));
            }
            if m.len() > MAX_FILE {
                return Err(too_large(&name));
            }
            let data = std::fs::read(&p).map_err(|_| format!("„{name}“ lässt sich nicht öffnen."))?;
            (name, data)
        }
    };
    if data.len() as u64 > MAX_FILE {
        return Err(too_large(&name));
    }
    if data.is_empty() {
        return Err(format!("„{name}“ ist leer."));
    }
    let kind = kind_of(&name, &data);
    if !is_receipt_file(kind) {
        return Err(if is_mail(&name) { format!("„{name}“ ist eine E-Mail. Bitte den Anhang hinzufügen.") } else { format!("„{name}“ ist kein Bild, kein PDF und keine E-Rechnung.") });
    }
    let broken = || format!("„{name}“ ist beschädigt oder mit einem Kennwort geschützt.");
    let pages = match kind {
        "application/pdf" => pdf::pages(&data).ok_or_else(broken)?,
        "text/xml" => {
            invoice::values(&data).ok_or_else(|| format!("„{name}“ ist keine E-Rechnung."))?;
            vec![]
        }
        "image/jpeg" | "image/png" | "image/webp" => {
            image::ImageReader::new(std::io::Cursor::new(&data)).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok()).ok_or_else(broken)?;
            vec![]
        }
        _ => vec![converted(&data).ok_or_else(|| format!("„{name}“ lässt sich auf diesem Computer nicht öffnen. Bitte als JPEG hinzufügen."))?],
    };
    let text = match kind {
        "text/xml" => String::new(),
        _ if pages.is_empty() => recognise(vec![data.clone()], PATIENCE),
        _ => recognise(pages.clone(), PATIENCE),
    };
    Ok(NewFile { kind: kind.into(), name, data, pages, text: if text.trim().is_empty() { String::new() } else { text }, codes: vec![] })
}

fn too_large(name: &str) -> String {
    format!("„{name}“ ist zu groß.")
}

fn is_mail(name: &str) -> bool {
    let n = name.to_lowercase();
    n.ends_with(".msg") || n.ends_with(".eml")
}

/// The text only helps the server, which reads the pictures itself. The system can take a minute the first time, and a
/// receipt must not wait for that.
const PATIENCE: Duration = Duration::from_secs(12);

/// The text on pictures, separated by form feeds: of as many as can be done in time.
fn recognise(pictures: Vec<Vec<u8>>, patience: Duration) -> String {
    let (tx, rx) = mpsc::channel();
    let end = Instant::now() + patience;
    std::thread::spawn(move || {
        for p in pictures {
            let text = system::recognise(&p).map(lines::text).unwrap_or_default();
            if Instant::now() > end || tx.send(text).is_err() {
                return;
            }
        }
    });
    let mut out = vec![];
    while let Ok(t) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
        out.push(t);
    }
    out.join("\u{c}")
}

/// Pictures of other kinds as JPEG.
fn converted(data: &[u8]) -> Option<Vec<u8>> {
    system::to_jpeg(data).or_else(|| jpeg(&image::load_from_memory(data).ok()?.into_rgb8()))
}

fn jpeg(i: &image::RgbImage) -> Option<Vec<u8>> {
    let mut out = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 86).encode_image(i).ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn data(name: &str, data: &[u8]) -> Incoming {
        Incoming::Data { name: name.into(), data: data.into() }
    }

    #[test]
    fn what_is_no_receipt_is_refused_with_the_reason() {
        let say = |n: &str, d: &[u8]| prepare(data(n, d)).unwrap_err();
        assert!(say("Liste.xlsx", b"PK\x03\x04....").contains("kein Bild"));
        assert!(say("AW Rechnung.msg", b"\xd0\xcf\x11\xe0....").contains("Anhang"));
        assert!(say("leer.pdf", b"").contains("leer"));
        assert!(say("kaputt.pdf", b"%PDF-1.7 nichts").contains("beschädigt"));
        assert!(say("kaputt.jpg", b"\xff\xd8\xff\xe0 nichts").contains("beschädigt"));
        assert!(say("daten.xml", b"<?xml version='1.0'?><a/>").contains("keine E-Rechnung"));
        assert!(prepare(Incoming::Path(std::env::temp_dir())).unwrap_err().contains("Ordner"));
        assert!(prepare(Incoming::Path("gibt/es/nicht.pdf".into())).unwrap_err().contains("nicht öffnen"));
    }

    #[test]
    fn a_tiff_gets_a_page_everybody_can_show() {
        let mut out = Cursor::new(vec![]);
        image::RgbImage::from_pixel(80, 60, image::Rgb([10, 200, 30])).write_to(&mut out, image::ImageFormat::Tiff).unwrap();
        let f = prepare(data("Scan.tif", &out.into_inner())).unwrap();
        assert_eq!((f.kind.as_str(), f.pages.len()), ("image/tiff", 1));
        let p = image::load_from_memory(&f.pages[0]).unwrap().into_rgb8();
        assert!(p.dimensions() == (80, 60) && p.get_pixel(40, 30)[1] > 180);
    }

    /// Needs the system's recognition; the computers of the CI have it.
    #[cfg(any(target_os = "macos", windows))]
    #[test]
    fn the_text_of_a_receipt_is_recognised() {
        #[cfg(windows)]
        println!("Sprache: {:?}", system::language());
        let text = recognise(vec![groschen_samples::TAXI.picture.to_vec()], Duration::from_secs(300));
        println!("{text}");
        assert!(text.contains("23,50"), "{text}");
    }

    /// One after the other, each on its own thread, as receipts come in.
    #[cfg(windows)]
    #[test]
    fn windows_is_asked_again_and_again() {
        let mut tiff = Cursor::new(vec![]);
        image::RgbImage::from_pixel(80, 60, image::Rgb([10, 200, 30])).write_to(&mut tiff, image::ImageFormat::Tiff).unwrap();
        for _ in 0..5 {
            assert!(system::to_jpeg(tiff.get_ref()).is_some());
            assert!(system::recognise(groschen_samples::TAXI.picture).is_some_and(|w| !w.is_empty()));
        }
    }

    #[test]
    fn nobody_waits_for_the_recognition() {
        let t = Instant::now();
        assert_eq!(recognise(vec![groschen_samples::TAXI.picture.to_vec(); 50], Duration::ZERO), "");
        assert!(t.elapsed() < Duration::from_secs(2));
    }
}
