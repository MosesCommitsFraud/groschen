//! The files that need the most memory, to see that the server's container is large enough for them:
//! `worst make <folder>` writes them, `worst read <file>...` reads them all at the same time, with an AI that is only
//! pretended. CI does it inside the image, see `.github/workflows/ci-server.yml`.

#[path = "../tests/common/mod.rs"]
mod common;

use common::{Fake, Say, copied, ctx, good};
use flate2::{Compression, write::ZlibEncoder};
use groschen_model::{FileRef, Page, Receipt};
use groschen_reading::{Files, Problem, read};
use groschen_samples::MEAL;
use image::codecs::jpeg::JpegEncoder;
use image::{ImageFormat, RgbImage, imageops};
use std::collections::HashMap;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The sample receipt, as large as wanted and with the noise of a camera.
fn photo(w: u32, h: u32) -> RgbImage {
    let small = image::load_from_memory(MEAL.picture).unwrap().into_rgb8();
    let mut img = imageops::thumbnail(&small, w, h);
    let mut x = 1u32;
    for p in img.pixels_mut() {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        p.0 = p.0.map(|c| c.saturating_add((x >> 28) as u8));
    }
    img
}

fn jpeg(img: &RgbImage) -> Vec<u8> {
    let mut out = vec![];
    JpegEncoder::new_with_quality(&mut out, 90).encode_image(img).unwrap();
    out
}

fn packed(img: &RgbImage, format: ImageFormat) -> Vec<u8> {
    let mut out = Cursor::new(vec![]);
    img.write_to(&mut out, format).unwrap();
    out.into_inner()
}

fn zip(unit: &[u8], times: usize) -> Vec<u8> {
    let mut z = ZlibEncoder::new(vec![], Compression::best());
    let many = unit.repeat(1 << 16);
    for _ in 0..times >> 16 {
        z.write_all(&many).unwrap();
    }
    z.finish().unwrap()
}

/// A PDF of these objects; the first is the catalog.
fn pdf(objects: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = b"%PDF-1.5\n".to_vec();
    let mut at = vec![];
    for (i, (dict, stream)) in objects.iter().enumerate() {
        at.push(out.len());
        write!(out, "{} 0 obj\n{dict}\n", i + 1).unwrap();
        if !stream.is_empty() {
            out.extend(b"stream\n");
            out.extend(stream);
            out.extend(b"\nendstream\n");
        }
        out.extend(b"endobj\n");
    }
    let start = out.len();
    write!(out, "xref\n0 {}\n0000000000 65535 f \n", at.len() + 1).unwrap();
    at.iter().for_each(|a| out.write_all(format!("{a:010} 00000 n \n").as_bytes()).unwrap());
    write!(out, "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n", at.len() + 1).unwrap();
    out
}

/// One page with this as its content.
fn page(filter: &str, content: Vec<u8>) -> Vec<u8> {
    pdf(&[
        ("<< /Type /Catalog /Pages 2 0 R >>".into(), vec![]),
        ("<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(), vec![]),
        ("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << >> >>".into(), vec![]),
        (format!("<< /Length {} /Filter {filter} >>", content.len()), content),
    ])
}

fn scans(pages: usize, scan: &[u8], (w, h): (u32, u32)) -> Vec<u8> {
    let kids: String = (0..pages).map(|i| format!("{} 0 R ", 3 + i * 3)).collect();
    let mut all = vec![("<< /Type /Catalog /Pages 2 0 R >>".to_string(), vec![]), (format!("<< /Type /Pages /Kids [{kids}] /Count {pages} >>"), vec![])];
    for i in 0..pages {
        let n = 3 + i * 3;
        let show = b"q 595 0 0 842 0 0 cm /I Do Q".to_vec();
        all.push((format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents {} 0 R /Resources << /XObject << /I {} 0 R >> >> >>", n + 1, n + 2), vec![]));
        all.push((format!("<< /Length {} >>", show.len()), show));
        all.push((format!("<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>", scan.len()), scan.to_vec()));
    }
    pdf(&all)
}

fn png_header(w: u32, h: u32) -> Vec<u8> {
    let mut out = packed(&RgbImage::new(1, 1), ImageFormat::Png);
    out[16..20].copy_from_slice(&w.to_be_bytes());
    out[20..24].copy_from_slice(&h.to_be_bytes());
    let mut crc = flate2::Crc::new();
    crc.update(&out[12..29]);
    out[29..33].copy_from_slice(&crc.sum().to_be_bytes());
    out
}

fn jpeg_header(w: u16, h: u16) -> Vec<u8> {
    let mut out = jpeg(&RgbImage::new(16, 16));
    let at = out.windows(2).position(|b| b == [0xff, 0xc0]).unwrap();
    out[at + 5..at + 7].copy_from_slice(&h.to_be_bytes());
    out[at + 7..at + 9].copy_from_slice(&w.to_be_bytes());
    out
}

fn make(dir: &Path) {
    let put = |name: &str, data: Vec<u8>| {
        println!("{name}: {:.1} MB", data.len() as f64 / 1e6);
        std::fs::write(dir.join(name), data).unwrap();
    };
    std::fs::create_dir_all(dir).unwrap();
    put("photo-48mp.jpg", jpeg(&photo(8000, 6000)));
    put("tall.jpg", jpeg(&photo(1200, 12000)));
    // without noise, or the file alone would be too large
    let plain = imageops::thumbnail(&image::load_from_memory(MEAL.picture).unwrap().into_rgb8(), 8900, 6200);
    put("largest.png", packed(&plain, ImageFormat::Png));
    put("largest.webp", packed(&plain, ImageFormat::WebP));
    drop(plain);
    let scan = jpeg(&photo(2480, 3508));
    put("scan.page.jpg", scan.clone());
    put("scans-30.pdf", scans(30, &scan, (2480, 3508)));
    let times = 90_000_000 / scan.len() + 1;
    put("scans-90mb.pdf", scans(times, &scan, (2480, 3508)));
    put("bomb-60000.png", png_header(60_000, 60_000));
    put("bomb-60000.jpg", jpeg_header(60_000, 60_000));
    put("bomb-stream.pdf", page("/FlateDecode", zip(&[b' '; 16], 3 << 26)));
    let inner = zip(&[b' '; 16], 3 << 26);
    let mut twice = ZlibEncoder::new(vec![], Compression::best());
    twice.write_all(&inner).unwrap();
    put("bomb-twice.pdf", page("[/FlateDecode /FlateDecode]", twice.finish().unwrap()));
    // below what was the limit, but every few bytes become an object
    put("bomb-commands.pdf", page("/FlateDecode", zip(b"0 0 m\n", 18 << 20)));
    let mut many = ZlibEncoder::new(vec![], Compression::best());
    many.write_all(b"10 0 [").unwrap();
    many.write_all(&b"0 ".repeat(50 << 20)).unwrap();
    many.write_all(b"]").unwrap();
    let many = many.finish().unwrap();
    put(
        "bomb-objects.pdf",
        pdf(&[
            ("<< /Type /Catalog /Pages 2 0 R >>".into(), vec![]),
            ("<< /Type /Pages /Kids [] /Count 0 >>".into(), vec![]),
            (format!("<< /Type /ObjStm /N 1 /First 5 /Length {} /Filter /FlateDecode >>", many.len()), many),
        ]),
    );
}

/// As the server does it: from the disk each time.
struct Disk(HashMap<String, PathBuf>);

impl Files for Disk {
    fn load(&self, id: &str) -> Option<Vec<u8>> {
        std::fs::read(self.0.get(id)?).ok()
    }
}

/// What the whole container may take at the most while it reads; the rest up to 512 MB is for a busy server.
const MOST: u64 = 420;

/// The most memory ever used, in MB: by this process, and by the whole container with the process for the PDFs. Linux only.
fn peak() -> Option<(u64, u64)> {
    let all = std::fs::read_to_string("/proc/self/status").ok()?;
    let own = all.lines().find_map(|l| l.strip_prefix("VmHWM:"))?.trim().trim_end_matches("kB").trim().parse::<u64>().ok()?;
    let all = std::fs::read_to_string("/sys/fs/cgroup/memory.peak").ok()?.trim().parse::<u64>().ok()?;
    Some((own / 1000, all / 1_000_000))
}

fn receipt(path: &Path, disk: &mut HashMap<String, PathBuf>) -> Receipt {
    let mut file = |p: &Path| {
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        disk.insert(name.clone(), p.into());
        FileRef { id: name.clone(), size: std::fs::metadata(p).unwrap().len(), name, ..Default::default() }
    };
    let mut f = file(path);
    // what the device makes of a scanned PDF
    if f.name.starts_with("scans") {
        let p = file(&path.with_file_name("scan.page.jpg"));
        f.pages = vec![Page { id: p.id, size: p.size }; 30];
    }
    Receipt { files: vec![f], ..Default::default() }
}

fn main() {
    groschen_reading::isolate();
    tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap().block_on(run());
}

async fn run() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let files = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["make", dir] => return make(Path::new(dir)),
        ["read", ..] if args.len() > 1 => &args[1..],
        _ => return eprintln!("worst make <folder> | worst read <file>..."),
    };
    let fake = Fake::new(|a| Say::Json(if a.task == "lines" { copied(&groschen_samples::text(&MEAL)) } else { good(MEAL.name) })).await;
    let mut disk = HashMap::new();
    let receipts: Vec<Receipt> = files.iter().map(|f| receipt(Path::new(f), &mut disk)).collect();
    let disk = Disk(disk);
    let ctx = ctx();
    let mut ok = true;
    let all = receipts.iter().map(|r| async {
        let start = Instant::now();
        let out = read(r, &disk, &ctx, Some(&fake.server)).await;
        (r.files[0].name.clone(), out, start.elapsed())
    });
    for (name, out, time) in join(all).await {
        let bomb = name.starts_with("bomb") || name.starts_with("largest.webp");
        ok &= bomb == matches!(out, Err(Problem::Never(_)));
        let said = match out {
            Ok(_) => "gelesen".into(),
            Err(e) => format!("{e:?}"),
        };
        println!("{name:<20} {:>5.1} s  {said}", time.as_secs_f32());
    }
    if let Some((own, all)) = peak() {
        println!("{:<20} {own} MB, container {all} MB\n", "");
        ok &= all <= MOST;
    }
    std::process::exit(i32::from(!ok));
}

/// All at the same time.
async fn join<T>(all: impl Iterator<Item = impl Future<Output = T>>) -> Vec<T> {
    let mut all: Vec<_> = all.map(|f| (Box::pin(f), None)).collect();
    std::future::poll_fn(|cx| {
        for (f, out) in all.iter_mut().filter(|(_, o)| o.is_none()) {
            if let std::task::Poll::Ready(v) = f.as_mut().poll(cx) {
                *out = Some(v);
            }
        }
        if all.iter().all(|(_, o)| o.is_some()) { std::task::Poll::Ready(()) } else { std::task::Poll::Pending }
    })
    .await;
    all.into_iter().filter_map(|(_, o)| o).collect()
}
