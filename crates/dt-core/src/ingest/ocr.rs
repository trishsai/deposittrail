//! OCR through the operating system (macOS Vision, Windows.Media.Ocr), on demand only.
//! Nothing is loaded until a scanned page is actually read. Owner: package A.

use crate::error::{ApiError, ApiResult};

/// A line of recognised text. Coordinates are fractions of the image, from the top left.
pub struct TextBox {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub confidence_ppm: i64,
}

pub trait Recognizer {
    /// Read the text on a PNG image.
    fn recognize(&self, png: &[u8], width_px: u32, height_px: u32) -> ApiResult<Vec<TextBox>>;
}

/// The operating system's engine, or an explanation that there is none.
pub fn system() -> ApiResult<Box<dyn Recognizer>> {
    #[cfg(target_os = "macos")]
    {
        Ok(Box::new(mac::Vision))
    }
    #[cfg(windows)]
    {
        Ok(Box::new(win::Engine))
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        Err(unavailable())
    }
}

pub fn unavailable() -> ApiError {
    ApiError::Unavailable(
        "This is a scanned page and text recognition is not available on this computer. On Windows, add a language with OCR support in Settings, Time and language.".into(),
    )
}

#[cfg(target_os = "macos")]
mod mac {
    use objc2::AnyThread;
    use objc2::rc::{Retained, autoreleasepool};
    use objc2_foundation::{NSArray, NSData, NSDictionary};
    use objc2_vision::{
        VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel,
    };

    use super::{Recognizer, TextBox, unavailable};
    use crate::error::ApiResult;

    pub struct Vision;

    impl Recognizer for Vision {
        fn recognize(&self, png: &[u8], _width: u32, _height: u32) -> ApiResult<Vec<TextBox>> {
            autoreleasepool(|_| {
                let data = NSData::with_bytes(png);
                let request = VNRecognizeTextRequest::new();
                request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
                // Correction would "fix" account references and amounts into words.
                request.setUsesLanguageCorrection(false);
                let handler = VNImageRequestHandler::initWithData_options(
                    VNImageRequestHandler::alloc(),
                    &data,
                    &NSDictionary::new(),
                );
                let generic: Retained<VNRequest> =
                    Retained::into_super(Retained::into_super(request.clone()));
                handler
                    .performRequests_error(&NSArray::from_retained_slice(&[generic]))
                    .map_err(|_| unavailable())?;
                let mut out = Vec::new();
                for observation in request.results().iter().flat_map(|r| r.iter()) {
                    let candidates = observation.topCandidates(1);
                    let Some(best) = candidates.iter().next() else { continue };
                    // Vision measures from the bottom left.
                    let b = unsafe { observation.boundingBox() };
                    out.push(TextBox {
                        text: best.string().to_string(),
                        x: b.origin.x,
                        y: 1.0 - b.origin.y - b.size.height,
                        width: b.size.width,
                        height: b.size.height,
                        confidence_ppm: (f64::from(best.confidence()) * 1_000_000.0)
                            .clamp(0.0, 1_000_000.0) as i64,
                    });
                }
                Ok(out)
            })
        }
    }
}

#[cfg(windows)]
mod win {
    use windows::Graphics::Imaging::BitmapDecoder;
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
    use windows::core::Result;

    use super::{Recognizer, TextBox, unavailable};
    use crate::error::ApiResult;

    pub struct Engine;

    /// Windows reports no confidence, so every value it reads must be confirmed.
    const CONFIDENCE: i64 = 700_000;

    impl Recognizer for Engine {
        fn recognize(&self, png: &[u8], width: u32, height: u32) -> ApiResult<Vec<TextBox>> {
            run(png, f64::from(width), f64::from(height)).map_err(|_| unavailable())
        }
    }

    fn run(png: &[u8], width: f64, height: f64) -> Result<Vec<TextBox>> {
        let stream = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&stream)?;
        writer.WriteBytes(png)?;
        writer.StoreAsync()?.join()?;
        writer.DetachStream()?;
        stream.Seek(0)?;
        let bitmap =
            BitmapDecoder::CreateAsync(&stream)?.join()?.GetSoftwareBitmapAsync()?.join()?;
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
        let result = engine.RecognizeAsync(&bitmap)?.join()?;
        let mut out = Vec::new();
        for line in result.Lines()? {
            let (mut left, mut top, mut right, mut bottom) = (f64::MAX, f64::MAX, 0.0_f64, 0.0_f64);
            for word in line.Words()? {
                let r = word.BoundingRect()?;
                left = left.min(f64::from(r.X));
                top = top.min(f64::from(r.Y));
                right = right.max(f64::from(r.X + r.Width));
                bottom = bottom.max(f64::from(r.Y + r.Height));
            }
            out.push(TextBox {
                text: line.Text()?.to_string(),
                x: left / width,
                y: top / height,
                width: (right - left) / width,
                height: (bottom - top) / height,
                confidence_ppm: CONFIDENCE,
            });
        }
        Ok(out)
    }
}
