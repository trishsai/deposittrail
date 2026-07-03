//! PDF page to PNG through the operating system, so no PDF renderer is bundled:
//! CoreGraphics on macOS, Windows.Data.Pdf on Windows. Owner: package A.

use std::path::Path;

use crate::error::{ApiError, ApiResult};

pub struct Raster {
    pub png: Vec<u8>,
    pub width_px: u32,
    pub height_px: u32,
    /// Page size in PDF points, the space field regions use.
    pub width_pt: f64,
    pub height_pt: f64,
}

/// Pixels per PDF point. 2 reads well on screen and is enough for text recognition.
const SCALE: f64 = 2.0;
const MAX_SIDE: f64 = 4000.0;

fn failed() -> ApiError {
    ApiError::invalid("That page could not be drawn. The PDF may be damaged or password protected.")
}

#[cfg(target_os = "macos")]
pub fn render(path: &Path, page: u32) -> ApiResult<Raster> {
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_core_graphics::{
        CGBitmapContextCreate, CGBitmapContextCreateImage, CGBitmapContextGetData, CGColorSpace,
        CGContext, CGDataProvider, CGImageAlphaInfo, CGPDFBox, CGPDFDocument, CGPDFPage,
    };

    let bytes = std::fs::read(path)?;
    // SAFETY: the provider borrows `bytes`, which outlives the provider and the document.
    let provider = unsafe {
        CGDataProvider::with_data(std::ptr::null_mut(), bytes.as_ptr().cast(), bytes.len(), None)
    }
    .ok_or_else(failed)?;
    let document = CGPDFDocument::with_provider(Some(&provider)).ok_or_else(failed)?;
    let pdf_page = CGPDFDocument::page(Some(&document), page as usize).ok_or_else(failed)?;
    let media = CGPDFPage::box_rect(Some(&pdf_page), CGPDFBox::CropBox);
    let rotated = CGPDFPage::rotation_angle(Some(&pdf_page)).rem_euclid(180) == 90;
    let (w, h) = if rotated {
        (media.size.height, media.size.width)
    } else {
        (media.size.width, media.size.height)
    };
    if !(w >= 1.0 && h >= 1.0) {
        return Err(failed());
    }
    let scale = SCALE.min(MAX_SIDE / w.max(h));
    let (width, height) = ((w * scale).round() as usize, (h * scale).round() as usize);
    let space = CGColorSpace::new_device_rgb().ok_or_else(failed)?;
    // SAFETY: a null data pointer asks CoreGraphics to allocate the bitmap itself.
    let context = unsafe {
        CGBitmapContextCreate(
            std::ptr::null_mut(),
            width,
            height,
            8,
            width * 4,
            Some(&space),
            CGImageAlphaInfo::PremultipliedLast.0,
        )
    }
    .ok_or_else(failed)?;
    let whole = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(width as f64, height as f64));
    CGContext::set_rgb_fill_color(Some(&context), 1.0, 1.0, 1.0, 1.0);
    CGContext::fill_rect(Some(&context), whole);
    CGContext::scale_ctm(Some(&context), scale, scale);
    let target = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w, h));
    let transform =
        CGPDFPage::drawing_transform(Some(&pdf_page), CGPDFBox::CropBox, target, 0, true);
    CGContext::concat_ctm(Some(&context), transform);
    CGContext::draw_pdf_page(Some(&context), Some(&pdf_page));
    // Keeps the image machinery linked and confirms the drawing completed.
    CGBitmapContextCreateImage(Some(&context)).ok_or_else(failed)?;
    let data = CGBitmapContextGetData(Some(&context));
    if data.is_null() {
        return Err(failed());
    }
    // SAFETY: the context owns `height` rows of `width * 4` bytes and is alive here.
    let pixels = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), width * height * 4) };
    encode(pixels, width as u32, height as u32, w, h)
}

#[cfg(target_os = "macos")]
fn encode(
    rgba: &[u8],
    width: u32,
    height: u32,
    width_pt: f64,
    height_pt: f64,
) -> ApiResult<Raster> {
    let mut png = Vec::new();
    let mut encoder = ::png::Encoder::new(&mut png, width, height);
    encoder.set_color(::png::ColorType::Rgba);
    encoder.set_depth(::png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|_| failed())?;
    writer.write_image_data(rgba).map_err(|_| failed())?;
    writer.finish().map_err(|_| failed())?;
    Ok(Raster { png, width_px: width, height_px: height, width_pt, height_pt })
}

#[cfg(windows)]
pub fn render(path: &Path, page: u32) -> ApiResult<Raster> {
    windows_impl::render(path, page).map_err(|_| failed())
}

#[cfg(windows)]
mod windows_impl {
    use std::path::Path;

    use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
    use windows::Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream};
    use windows::core::{Error, Result};

    use super::{MAX_SIDE, Raster, SCALE};

    pub fn render(path: &Path, page: u32) -> Result<Raster> {
        let bytes = std::fs::read(path).map_err(|_| Error::empty())?;
        let input = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&input)?;
        writer.WriteBytes(&bytes)?;
        writer.StoreAsync()?.join()?;
        writer.DetachStream()?;
        input.Seek(0)?;
        let document = PdfDocument::LoadFromStreamAsync(&input)?.join()?;
        let pdf_page = document.GetPage(page.saturating_sub(1))?;
        let size = pdf_page.Size()?;
        let (w, h) = (f64::from(size.Width), f64::from(size.Height));
        let scale = SCALE.min(MAX_SIDE / w.max(h));
        let (width, height) = ((w * scale).round() as u32, (h * scale).round() as u32);
        let options = PdfPageRenderOptions::new()?;
        options.SetDestinationWidth(width)?;
        options.SetDestinationHeight(height)?;
        let output = InMemoryRandomAccessStream::new()?;
        pdf_page.RenderWithOptionsToStreamAsync(&output, &options)?.join()?;
        let length = u32::try_from(output.Size()?).map_err(|_| Error::empty())?;
        let reader = DataReader::CreateDataReader(&output.GetInputStreamAt(0)?)?;
        reader.LoadAsync(length)?.join()?;
        let mut png = vec![0; length as usize];
        reader.ReadBytes(&mut png)?;
        // Windows measures pages in 1/96 inch; points are 1/72.
        Ok(Raster {
            png,
            width_px: width,
            height_px: height,
            width_pt: w * 0.75,
            height_pt: h * 0.75,
        })
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn render(_path: &Path, _page: u32) -> ApiResult<Raster> {
    Err(ApiError::Unavailable("Page images are only available on macOS and Windows.".into()))
}
