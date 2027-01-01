//! Windows' own text recognition and picture decoders. HEIC needs an extension Windows 11 comes with.

use crate::lines::Word;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
use windows::core::{HSTRING, Result};

/// On a thread of its own, which belongs to no window and may wait.
fn aside<T: Send + 'static>(f: impl FnOnce() -> Option<T> + Send + 'static) -> Option<T> {
    std::thread::spawn(move || {
        // SAFETY: paired with the uninitialisation on the same thread, after everything from `f` is gone
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.ok()?;
        let r = f();
        unsafe { RoUninitialize() };
        r
    })
    .join()
    .ok()
    .flatten()
}

fn open(data: &[u8]) -> Result<BitmapDecoder> {
    let s = InMemoryRandomAccessStream::new()?;
    let w = DataWriter::CreateDataWriter(&s.GetOutputStreamAt(0)?)?;
    w.WriteBytes(data)?;
    w.StoreAsync()?.join()?;
    w.FlushAsync()?.join()?;
    BitmapDecoder::CreateAsync(&s)?.join()
}

pub fn recognise(picture: &[u8]) -> Option<Vec<Word>> {
    let data = picture.to_vec();
    aside(move || words(&data).ok())
}

/// German, or any other installed language with Latin letters: that still reads the numbers.
fn engine() -> Result<OcrEngine> {
    let german = Language::CreateLanguage(&HSTRING::from("de")).and_then(|l| OcrEngine::TryCreateFromLanguage(&l));
    german.or_else(|e| {
        let latin = OcrEngine::AvailableRecognizerLanguages()?.into_iter().filter(|l| l.Script().is_ok_and(|s| s == "Latn"));
        latin.map(|l| OcrEngine::TryCreateFromLanguage(&l)).find(|r| r.is_ok()).unwrap_or(Err(e))
    })
}

/// The language text is read in; none if Windows has no recognition installed.
#[cfg(test)]
pub fn language() -> Option<String> {
    aside(|| engine().and_then(|e| e.RecognizerLanguage()?.LanguageTag()).ok().map(|t| t.to_string_lossy()))
}

fn words(data: &[u8]) -> Result<Vec<Word>> {
    let engine = engine()?;
    let d = open(data)?;
    let (w, h, most) = (d.PixelWidth()?, d.PixelHeight()?, OcrEngine::MaxImageDimension()?);
    let t = BitmapTransform::new()?;
    let s = (most as f64 / w.max(h).max(1) as f64).min(1.);
    t.SetScaledWidth(((w as f64 * s) as u32).max(1))?;
    t.SetScaledHeight(((h as f64 * s) as u32).max(1))?;
    let b = d.GetSoftwareBitmapTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied, &t, ExifOrientationMode::RespectExifOrientation, ColorManagementMode::DoNotColorManage)?.join()?;
    let mut out = vec![];
    for line in engine.RecognizeAsync(&b)?.join()?.Lines()? {
        for w in line.Words()? {
            let r = w.BoundingRect()?;
            out.push(Word { text: w.Text()?.to_string_lossy(), x: r.X.into(), y: r.Y.into(), w: r.Width.into(), h: r.Height.into() });
        }
    }
    Ok(out)
}

pub fn to_jpeg(picture: &[u8]) -> Option<Vec<u8>> {
    let data = picture.to_vec();
    let (w, h, rgba) = aside(move || pixels(&data).ok())?;
    let rgb = rgba.as_chunks::<4>().0.iter().flat_map(|c| [c[0], c[1], c[2]]).collect();
    crate::jpeg(&image::RgbImage::from_raw(w, h, rgb)?)
}

fn pixels(data: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    let d = open(data)?;
    let p = d.GetPixelDataTransformedAsync(BitmapPixelFormat::Rgba8, BitmapAlphaMode::Ignore, &BitmapTransform::new()?, ExifOrientationMode::RespectExifOrientation, ColorManagementMode::ColorManageToSRgb)?.join()?;
    Ok((d.OrientedPixelWidth()?, d.OrientedPixelHeight()?, p.DetachPixelData()?.to_vec()))
}
