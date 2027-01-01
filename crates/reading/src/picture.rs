//! Pictures: small enough for a model and for 512 MB of memory, large enough to read.

use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::{DynamicImage, GrayImage, ImageDecoder, ImageError, ImageFormat, ImageReader, RgbImage};
use std::io::Cursor;
use std::panic::catch_unwind;

/// Of one picture when it is unpacked; 50 megapixels of a photo.
const MAX_BYTES: u64 = 160 * 1024 * 1024;
/// What is kept of it.
const MAX_PIXELS: f64 = 10e6;
/// The longest edge of what a model gets to see.
const EDGE: u32 = 1800;
/// Taller than this times the width: cut into parts, so that the print stays legible.
const TALL: f64 = 2.2;
/// A till roll is readable at this width.
const ROLL: u32 = 1000;
const OVERLAP: u32 = 180;

#[derive(Debug, Default)]
pub struct Prepared {
    /// JPEGs from top to bottom.
    pub parts: Vec<Vec<u8>>,
    /// Contents of QR codes.
    pub codes: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Refused {
    TooLarge,
    Broken,
}

pub fn prepare(data: &[u8], most_parts: usize, codes: bool) -> Result<Prepared, Refused> {
    catch_unwind(|| {
        let img = load(data)?;
        let found = if codes { read_codes(&img) } else { vec![] };
        Ok(Prepared { parts: parts(&img, most_parts), codes: found })
    })
    .unwrap_or(Err(Refused::Broken))
}

fn refused(e: ImageError) -> Refused {
    if matches!(e, ImageError::Limits(_)) { Refused::TooLarge } else { Refused::Broken }
}

fn load(data: &[u8]) -> Result<RgbImage, Refused> {
    let mut reader = ImageReader::new(Cursor::new(data)).with_guessed_format().map_err(|_| Refused::Broken)?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_BYTES + MAX_BYTES / 4);
    reader.limits(limits);
    let twice = reader.format() == Some(ImageFormat::WebP) || is_progressive(data);
    let mut decoder = reader.into_decoder().map_err(refused)?;
    if decoder.total_bytes() > if twice { MAX_BYTES / 2 } else { MAX_BYTES } {
        return Err(Refused::TooLarge);
    }
    let turn = decoder.orientation().ok();
    let mut img = DynamicImage::from_decoder(decoder).map_err(refused)?;
    let (w, h) = (img.width() as f64, img.height() as f64);
    let scale = (MAX_PIXELS / (w * h)).sqrt();
    if scale < 1. {
        img = img.thumbnail_exact((w * scale).round().max(1.) as u32, (h * scale).round().max(1.) as u32);
    }
    // what is transparent is white paper
    let mut img = if img.color().has_alpha() {
        let mut white = image::RgbaImage::from_pixel(img.width(), img.height(), image::Rgba([255; 4]));
        imageops::overlay(&mut white, &img.to_rgba8(), 0, 0);
        DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(white).to_rgb8())
    } else {
        DynamicImage::ImageRgb8(img.into_rgb8())
    };
    if let Some(t) = turn {
        img.apply_orientation(t);
    }
    Ok(img.into_rgb8())
}

/// These JPEGs are held in memory more than once while they are unpacked, like every WebP.
fn is_progressive(data: &[u8]) -> bool {
    let mut at = 2;
    while let Some([0xff, kind, a, b]) = data.get(at..at + 4) {
        match kind {
            0xc2 | 0xc6 | 0xca | 0xce => return true,
            0xc0..=0xc1 | 0xda => return false,
            _ => at += 2 + u16::from_be_bytes([*a, *b]) as usize,
        }
    }
    false
}

fn jpeg(img: &RgbImage) -> Option<Vec<u8>> {
    let mut out = vec![];
    JpegEncoder::new_with_quality(&mut out, 82).encode_image(img).ok()?;
    Some(out)
}

fn fit(img: &RgbImage, w: u32, h: u32) -> RgbImage {
    if w < img.width() { imageops::thumbnail(img, w.max(1), h.max(1)) } else { img.clone() }
}

fn parts(img: &RgbImage, most: usize) -> Vec<Vec<u8>> {
    let (w, h) = img.dimensions();
    if most == 0 || w == 0 || h == 0 {
        return vec![];
    }
    if (h as f64) < w as f64 * TALL || most == 1 {
        let s = (EDGE as f64 / w.max(h) as f64).min(1.);
        return jpeg(&fit(img, (w as f64 * s).round() as u32, (h as f64 * s).round() as u32)).into_iter().collect();
    }
    // as wide as useful, but not in more parts than allowed
    let room = (most as u32 * (EDGE - OVERLAP) + OVERLAP) as f64;
    let s = (ROLL as f64 / w as f64).min(room / h as f64).min(1.);
    let small = fit(img, (w as f64 * s).round() as u32, (h as f64 * s).round() as u32);
    let (w, h) = small.dimensions();
    let (mut out, mut y) = (vec![], 0);
    loop {
        let end = (y + EDGE).min(h);
        // the last one as tall as the others
        let from = if end == h { h.saturating_sub(EDGE) } else { y };
        out.extend(jpeg(&imageops::crop_imm(&small, 0, from, w, end - from).to_image()));
        if end == h || out.len() >= most {
            return out;
        }
        y = end - OVERLAP;
    }
}

/// The same picture a little different: grey, with more contrast and in another size. Whoever reads both wrongly in
/// the same way is at least not fooled by the same pixels.
pub fn other_view(part: &[u8], scale: f32) -> Option<Vec<u8>> {
    catch_unwind(|| {
        let img = image::load_from_memory(part).ok()?.into_luma8();
        let (w, h) = img.dimensions();
        let mut count = [0u32; 256];
        img.pixels().for_each(|p| count[p[0] as usize] += 1);
        let at = |share: f64| {
            let (mut sum, goal) = (0, (w as f64 * h as f64 * share) as u32);
            count.iter().position(|c| {
                sum += c;
                sum > goal
            })
        };
        let (dark, light) = (at(0.01)? as f32, at(0.9)? as f32);
        let mut img = imageops::resize(&img, ((w as f32 * scale) as u32).max(1), ((h as f32 * scale) as u32).max(1), FilterType::Triangle);
        for p in img.pixels_mut() {
            p[0] = ((p[0] as f32 - dark) / (light - dark).max(1.) * 255.).clamp(0., 255.) as u8;
        }
        let mut out = vec![];
        JpegEncoder::new_with_quality(&mut out, 85).encode_image(&img).ok()?;
        Some(out)
    })
    .ok()
    .flatten()
}

fn read_codes(img: &RgbImage) -> Vec<String> {
    let grey = imageops::grayscale(img);
    let mut found = find_codes(&grey);
    if found.is_empty() && grey.width().max(grey.height()) > 1200 {
        // blurred or noisy ones show when it is smaller
        let (w, h) = grey.dimensions();
        found = find_codes(&imageops::thumbnail(&grey, w / 2, h / 2));
    } else if found.is_empty() {
        let (w, h) = grey.dimensions();
        found = find_codes(&imageops::resize(&grey, w * 2, h * 2, FilterType::Triangle));
    }
    found
}

fn find_codes(img: &GrayImage) -> Vec<String> {
    let (w, h) = img.dimensions();
    let mut p = rqrr::PreparedImage::prepare_from_greyscale(w as usize, h as usize, |x, y| img.get_pixel(x as u32, y as u32)[0]);
    p.detect_grids().iter().take(10).filter_map(|g| g.decode().ok()).map(|(_, text)| text).filter(|t| t.len() <= 5_000).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use groschen_samples::{BAKERY, HOTEL, MEAL, TAXI, till_code};

    fn size(j: &[u8]) -> (u32, u32) {
        image::load_from_memory(j).map(|i| (i.width(), i.height())).unwrap()
    }

    #[test]
    fn finds_the_till_codes() {
        for s in [&MEAL, &BAKERY] {
            assert_eq!(prepare(s.picture, 6, true).unwrap().codes, [till_code(s.name).unwrap()], "{}", s.name);
        }
        assert!(prepare(TAXI.picture, 6, true).unwrap().codes.is_empty());
    }

    #[test]
    fn sizes_and_parts() {
        assert_eq!(prepare(HOTEL.picture, 6, false).unwrap().parts.len(), 1);
        let png = |w, h| {
            let mut out = Cursor::new(vec![]);
            RgbImage::from_pixel(w, h, image::Rgb([200; 3])).write_to(&mut out, image::ImageFormat::Png).unwrap();
            out.into_inner()
        };
        let p = prepare(&png(4000, 3000), 6, false).unwrap().parts;
        assert_eq!((p.len(), size(&p[0])), (1, (1800, 1350)));
        // a long receipt stays wide enough to read
        let p = prepare(&png(1000, 6000), 6, false).unwrap().parts;
        assert_eq!((p.len(), size(&p[0]), size(&p[3])), (4, (1000, 1800), (1000, 1800)));
        let p = prepare(&png(1000, 20000), 6, false).unwrap().parts;
        assert!(p.len() == 6 && size(&p[0]).0 > 450, "{} {:?}", p.len(), size(&p[0]));
        assert!(size(&other_view(&p[0], 0.85).unwrap()).0 < size(&p[0]).0);
    }

    #[test]
    fn turns_the_way_the_camera_was_held() {
        // JPEG with an EXIF block that says: turn by 90 degrees
        let mut j = vec![];
        JpegEncoder::new(&mut j).encode_image(&RgbImage::from_fn(300, 200, |x, _| image::Rgb([if x < 150 { 0 } else { 255 }; 3]))).unwrap();
        let exif: &[u8] = b"\xff\xe1\x00\x22Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
        j.splice(2..2, exif.iter().copied());
        let p = prepare(&j, 6, false).unwrap().parts;
        assert_eq!(size(&p[0]), (200, 300));
        let img = image::load_from_memory(&p[0]).unwrap().into_luma8();
        assert!(img.get_pixel(100, 10)[0] < 50 && img.get_pixel(100, 290)[0] > 200);
    }

    #[test]
    fn tells_progressive_pictures() {
        assert!(!is_progressive(TAXI.picture) && !is_progressive(b"") && !is_progressive(b"\x89PNG"));
        assert!(is_progressive(b"\xff\xd8\xff\xe0\0\x04ab\xff\xc2\0\x0b"));
    }

    #[test]
    fn nonsense_is_refused() {
        assert!(prepare(b"", 6, true).is_err() && prepare(b"\xff\xd8\xff\xe0abc", 6, true).is_err());
        // claims to be 30000 x 30000
        let mut bmp = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\x75\x30\0\0\x75\x30\x08\x02\0\0\0".to_vec();
        bmp.extend([0; 40]);
        assert!(prepare(&bmp, 6, true).is_err());
    }
}
