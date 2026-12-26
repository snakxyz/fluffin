// Copyright (c) 2026 Fluffin. All rights reserved. See LICENSE.
use crate::error::*;

pub const MOST_PAGES: usize = 300;

#[cfg(not(windows))]
pub fn picture(_: &[u8]) -> Result<String> {
    Err(Error::Invalid("Reading text from pictures needs Windows.".into()))
}
#[cfg(not(windows))]
pub fn pages(_: &[u8], _: &[usize]) -> Result<Vec<String>> {
    picture(&[]).map(|_| vec![])
}

#[cfg(windows)]
pub use reader::{jpeg, pages, picture, places};

#[cfg(windows)]
mod reader {
    use super::*;
    use windows::{
        Data::Pdf::{PdfDocument, PdfPageRenderOptions},
        Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapEncoder, BitmapInterpolationMode, BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode},
        Media::Ocr::OcrEngine,
        Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream},
    };

    const WIDE: u32 = 2200;

    fn bad(e: windows::core::Error) -> Error {
        Error::Runtime(format!("Windows could not read this picture: {}", e.message()))
    }
    fn stream(bytes: &[u8]) -> windows::core::Result<InMemoryRandomAccessStream> {
        let s = InMemoryRandomAccessStream::new()?;
        let w = DataWriter::CreateDataWriter(&s.GetOutputStreamAt(0)?)?;
        w.WriteBytes(bytes)?;
        w.StoreAsync()?.join()?;
        w.FlushAsync()?.join()?;
        s.Seek(0)?;
        Ok(s)
    }
    fn engine() -> Result<OcrEngine> {
        if let Ok(e) = OcrEngine::TryCreateFromUserProfileLanguages() {
            return Ok(e);
        }
        OcrEngine::AvailableRecognizerLanguages()
            .and_then(|l| l.GetAt(0))
            .and_then(|l| OcrEngine::TryCreateFromLanguage(&l))
            .map_err(|_| Error::NotFound("Windows has no text reader for your language yet. Open Windows Settings, Time and language, Language, and add the optional feature for text recognition.".into()))
    }
    fn read(e: &OcrEngine, s: &InMemoryRandomAccessStream) -> windows::core::Result<String> {
        Ok(lines(e, s)?.into_iter().map(|l| l.0 + "\n").collect())
    }
    pub type Placed = (String, i32, i32, i32, i32);
    fn lines(e: &OcrEngine, s: &InMemoryRandomAccessStream) -> windows::core::Result<Vec<Placed>> {
        let d = BitmapDecoder::CreateAsync(s)?.join()?;
        let (w, h) = (d.PixelWidth()?.max(1), d.PixelHeight()?.max(1));
        let most = OcrEngine::MaxImageDimension()?.min(4000) as f64;
        let scale = (WIDE as f64 / w as f64).clamp(1.0, 3.0).min(most / w.max(h) as f64);
        let t = BitmapTransform::new()?;
        t.SetScaledWidth(((w as f64 * scale) as u32).max(1))?;
        t.SetScaledHeight(((h as f64 * scale) as u32).max(1))?;
        t.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
        let b = d.GetSoftwareBitmapTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied, &t, ExifOrientationMode::RespectExifOrientation, ColorManagementMode::DoNotColorManage)?.join()?;
        let mut out = vec![];
        for l in e.RecognizeAsync(&b)?.join()?.Lines()? {
            let (mut x, mut y, mut r, mut d) = (f64::MAX, f64::MAX, 0f64, 0f64);
            for w in l.Words()? {
                let b = w.BoundingRect()?;
                (x, y) = (x.min(b.X as f64), y.min(b.Y as f64));
                (r, d) = (r.max((b.X + b.Width) as f64), d.max((b.Y + b.Height) as f64));
            }
            let at = |v: f64| (v / scale) as i32;
            out.push((l.Text()?.to_string_lossy(), at(x), at(y), at(r - x), at(d - y)));
        }
        Ok(out)
    }

    pub fn places(bytes: &[u8]) -> Result<Vec<Placed>> {
        let e = engine()?;
        stream(bytes).and_then(|s| lines(&e, &s)).map_err(bad)
    }
    pub fn jpeg(bytes: &[u8], widest: u32) -> Result<Vec<u8>> {
        let make = || -> windows::core::Result<Vec<u8>> {
            let d = BitmapDecoder::CreateAsync(&stream(bytes)?)?.join()?;
            let (w, h) = (d.PixelWidth()?.max(1), d.PixelHeight()?.max(1));
            let out = InMemoryRandomAccessStream::new()?;
            let e = BitmapEncoder::CreateAsync(BitmapEncoder::JpegEncoderId()?, &out)?.join()?;
            let b = d.GetSoftwareBitmapConvertedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Ignore)?.join()?;
            e.SetSoftwareBitmap(&b)?;
            if w > widest {
                let t = e.BitmapTransform()?;
                t.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
                t.SetScaledWidth(widest)?;
                t.SetScaledHeight((h as u64 * widest as u64 / w as u64).max(1) as u32)?;
            }
            e.FlushAsync()?.join()?;
            let n = out.Size()? as u32;
            let r = DataReader::CreateDataReader(&out.GetInputStreamAt(0)?)?;
            r.LoadAsync(n)?.join()?;
            let mut v = vec![0; n as usize];
            r.ReadBytes(&mut v)?;
            Ok(v)
        };
        make().map_err(bad)
    }

    pub fn picture(bytes: &[u8]) -> Result<String> {
        let e = engine()?;
        stream(bytes).and_then(|s| read(&e, &s)).map_err(bad)
    }
    pub fn pages(bytes: &[u8], wanted: &[usize]) -> Result<Vec<String>> {
        let e = engine()?;
        let d = stream(bytes).and_then(|s| PdfDocument::LoadFromStreamAsync(&s)?.join()).map_err(bad)?;
        wanted.iter().map(|n| {
            let one = || -> windows::core::Result<String> {
                let p = d.GetPage(*n as u32)?;
                let o = PdfPageRenderOptions::new()?;
                o.SetDestinationWidth(WIDE)?;
                let s = InMemoryRandomAccessStream::new()?;
                p.RenderWithOptionsToStreamAsync(&s, &o)?.join()?;
                s.Seek(0)?;
                read(&e, &s)
            };
            one().map_err(bad)
        }).collect()
    }
}
