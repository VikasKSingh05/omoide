use std::io::Cursor;

use image::RgbaImage;
use omoide_core::OcrEngine;
use windows::Graphics::Imaging::BitmapDecoder;
use windows::Media::Ocr::OcrEngine as WinOcrEngine;
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

/// Local, opt-in OCR using Windows.Media.Ocr. No model download or network call.
pub struct WindowsOcrEngine;

impl OcrEngine for WindowsOcrEngine {
    fn recognize(&self, image: &RgbaImage) -> Result<String, String> {
        let mut png = Cursor::new(Vec::new());
        image
            .write_to(&mut png, image::ImageFormat::Png)
            .map_err(|error| error.to_string())?;

        let stream = InMemoryRandomAccessStream::new().map_err(|error| error.to_string())?;
        let writer = DataWriter::new().map_err(|error| error.to_string())?;
        writer
            .WriteBytes(&png.into_inner())
            .map_err(|error| error.to_string())?;
        let buffer = writer.DetachBuffer().map_err(|error| error.to_string())?;
        stream
            .WriteAsync(&buffer)
            .map_err(|error| error.to_string())?
            .join()
            .map_err(|error| error.to_string())?;
        stream.Seek(0).map_err(|error| error.to_string())?;

        let decoder = BitmapDecoder::CreateAsync(&stream)
            .map_err(|error| error.to_string())?
            .join()
            .map_err(|error| error.to_string())?;
        let frame = decoder
            .GetFrameAsync(0)
            .map_err(|error| error.to_string())?
            .join()
            .map_err(|error| error.to_string())?;
        let bitmap = frame
            .GetSoftwareBitmapAsync()
            .map_err(|error| error.to_string())?
            .join()
            .map_err(|error| error.to_string())?;
        let engine =
            WinOcrEngine::TryCreateFromUserProfileLanguages().map_err(|error| error.to_string())?;
        let result = engine
            .RecognizeAsync(&bitmap)
            .map_err(|error| error.to_string())?
            .join()
            .map_err(|error| error.to_string())?;
        Ok(result
            .Text()
            .map_err(|error| error.to_string())?
            .to_string_lossy())
    }
}
