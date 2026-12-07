//! Local OCR via `Windows.Media.Ocr` (no external model or language DLL).

use crate::capture::CapturedImage;

pub fn recognize(image: &CapturedImage) -> Option<String> {
    imp::recognize(image)
}

#[cfg(windows)]
mod imp {
    use std::future::IntoFuture;

    use super::CapturedImage;
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Security::Cryptography::CryptographicBuffer;
    use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    #[allow(unknown_lints, clippy::chunks_exact_to_as_chunks)]
    pub fn recognize(image: &CapturedImage) -> Option<String> {
        if image.width == 0 || image.height == 0 {
            return None;
        }

        // OCR wants BGRA; the capture pipeline stores RGBA.
        let mut bgra = image.rgba.clone();
        for pixel in bgra.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }

        // UIA may already have initialized COM on this worker thread; ignore
        // S_FALSE / RPC_E_CHANGED_MODE.
        unsafe {
            CoInitializeEx(std::ptr::null(), COINIT_MULTITHREADED as u32);
        }

        let buffer = CryptographicBuffer::CreateFromByteArray(&bgra).ok()?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
            &buffer,
            BitmapPixelFormat::Bgra8,
            image.width as i32,
            image.height as i32,
        )
        .ok()?;

        let engine = OcrEngine::TryCreateFromUserProfileLanguages()
            .or_else(|_| {
                let language = windows::Globalization::Language::CreateLanguage(
                    &windows::core::HSTRING::from("en-US"),
                )?;
                OcrEngine::TryCreateFromLanguage(&language)
            })
            .ok()?;

        let operation = engine.RecognizeAsync(&bitmap).ok()?;
        let result = pollster::block_on(operation.into_future()).ok()?;
        let text = result.Text().ok()?.to_string();
        if text.trim().is_empty() {
            None
        } else {
            Some(text)
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::CapturedImage;

    pub fn recognize(_image: &CapturedImage) -> Option<String> {
        None
    }
}
