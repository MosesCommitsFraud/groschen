//! Makes `assets/icon.ico` and `assets/icon.icns` from the drawings: `cargo run -p groschen --example icons`.

use resvg::{tiny_skia, usvg};
use std::path::Path;

/// `body`: how much of the picture the drawing fills.
fn png(svg: &str, size: u32, body: f32) -> Vec<u8> {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).expect("drawing");
    let mut p = tiny_skia::Pixmap::new(size, size).expect("size");
    let (k, edge) = (size as f32 * body / tree.size().width(), size as f32 * (1. - body) / 2.);
    resvg::render(&tree, tiny_skia::Transform::from_scale(k, k).post_translate(edge, edge), &mut p.as_mut());
    p.encode_png().expect("png")
}

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let read = |n: &str| std::fs::read_to_string(dir.join(n)).expect(n);
    let (large, small) = (read("icon.svg"), read("icon-klein.svg"));

    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 128, 256];
    let pictures: Vec<_> = sizes.iter().map(|s| png(if *s <= 32 { &small } else { &large }, *s, 1.)).collect();
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut at = 6 + 16 * sizes.len() as u32;
    for (s, p) in sizes.iter().zip(&pictures) {
        // 256 is written as 0
        ico.extend([*s as u8, *s as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((p.len() as u32).to_le_bytes());
        ico.extend(at.to_le_bytes());
        at += p.len() as u32;
    }
    pictures.iter().for_each(|p| ico.extend(p));
    std::fs::write(dir.join("icon.ico"), ico).expect("icon.ico");

    // on a Mac icons leave a margin around the body
    let mut body = vec![];
    for (kind, size) in [(b"icp4", 16u32), (b"icp5", 32), (b"ic11", 32), (b"ic12", 64), (b"ic07", 128), (b"ic13", 256), (b"ic08", 256), (b"ic14", 512), (b"ic09", 512), (b"ic10", 1024)] {
        let p = png(if size <= 32 { &small } else { &large }, size, 824. / 1024.);
        body.extend(kind);
        body.extend((p.len() as u32 + 8).to_be_bytes());
        body.extend(p);
    }
    let mut icns = b"icns".to_vec();
    icns.extend((body.len() as u32 + 8).to_be_bytes());
    icns.extend(body);
    std::fs::write(dir.join("icon.icns"), icns).expect("icon.icns");
}
