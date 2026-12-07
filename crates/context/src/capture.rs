//! Window pixel capture (GDI) and JPEG encoding.
//!
//! `PrintWindow(PW_RENDERFULLCONTENT)` is tried first because it works even
//! when the window is partially covered. Some GPU/layered windows return a
//! black bitmap; in that case we fall back to `BitBlt` from the screen DC
//! cropped to the window frame.

use std::ffi::c_void;
use std::io::Cursor;
use std::ptr;

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, RgbaImage};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS,
    SRCCOPY,
};
use windows_sys::Win32::Storage::Xps::PrintWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::PW_RENDERFULLCONTENT;

const MAX_SIDE: i32 = 8_000;

#[derive(Debug, Clone)]
pub struct CapturedImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Capture the window frame `(left, top, right, bottom)` in physical pixels.
#[allow(unknown_lints, clippy::chunks_exact_to_as_chunks)]
pub fn capture_window(hwnd: isize, rect: (i32, i32, i32, i32)) -> Option<CapturedImage> {
    let (left, top, right, bottom) = rect;
    let width = right - left;
    let height = bottom - top;
    if width <= 0 || height <= 0 || width > MAX_SIDE || height > MAX_SIDE {
        return None;
    }

    unsafe {
        let screen_dc = GetDC(ptr::null_mut());
        if screen_dc.is_null() {
            return None;
        }
        let memory_dc = CreateCompatibleDC(screen_dc);
        if memory_dc.is_null() {
            ReleaseDC(ptr::null_mut(), screen_dc);
            return None;
        }
        let bitmap = CreateCompatibleBitmap(screen_dc, width, height);
        if bitmap.is_null() {
            DeleteDC(memory_dc);
            ReleaseDC(ptr::null_mut(), screen_dc);
            return None;
        }
        let previous = SelectObject(memory_dc, bitmap);

        // 1) BitBlt from the screen. This is the reliable path for Chromium,
        // Electron and GPU-rendered windows, which often paint a blank surface
        // through PrintWindow. The context capsule is excluded from capture
        // with WDA_EXCLUDEFROMCAPTURE, so it cannot leak into the frame.
        let copied = BitBlt(
            memory_dc,
            0,
            0,
            width,
            height,
            screen_dc,
            left,
            top,
            SRCCOPY | CAPTUREBLT,
        );
        let mut pixels = if copied != 0 {
            read_bitmap(memory_dc, bitmap, width, height)
        } else {
            None
        };

        // 2) PrintWindow fallback for covered windows or when BitBlt failed.
        if pixels.as_ref().map(|data| is_blank(data)).unwrap_or(true) {
            let printed = PrintWindow(hwnd as HWND, memory_dc, PW_RENDERFULLCONTENT);
            if printed != 0 {
                pixels = read_bitmap(memory_dc, bitmap, width, height);
            }
        }

        SelectObject(memory_dc, previous);
        DeleteObject(bitmap);
        DeleteDC(memory_dc);
        ReleaseDC(ptr::null_mut(), screen_dc);

        let rgba = pixels?;
        if is_blank(&rgba) {
            return None;
        }
        Some(CapturedImage {
            width: width as u32,
            height: height as u32,
            rgba,
        })
    }
}

#[allow(unknown_lints, clippy::chunks_exact_to_as_chunks)]
unsafe fn read_bitmap(
    memory_dc: *mut c_void,
    bitmap: *mut c_void,
    width: i32,
    height: i32,
) -> Option<Vec<u8>> {
    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: width,
        // Negative height requests a top-down bitmap.
        biHeight: -height,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..Default::default()
    };

    let mut buffer = vec![0u8; (width as usize) * (height as usize) * 4];
    let lines = GetDIBits(
        memory_dc,
        bitmap,
        0,
        height as u32,
        buffer.as_mut_ptr() as *mut c_void,
        &mut info,
        DIB_RGB_COLORS,
    );
    if lines == 0 {
        return None;
    }

    // GDI gives BGRA; convert to RGBA for the image crate and OCR.
    for pixel in buffer.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    Some(buffer)
}

/// A fully black frame usually means the renderer refused to paint (DRM or a
/// GPU surface). We fall back to BitBlt in that case and give up if it is still
/// black.
fn is_blank(rgba: &[u8]) -> bool {
    if rgba.len() < 4 {
        return true;
    }
    let step = (rgba.len() / 4 / 128).max(1) * 4;
    let mut checked = 0usize;
    let mut non_black = 0usize;
    for index in (0..rgba.len().saturating_sub(3)).step_by(step) {
        checked += 1;
        if rgba[index] > 8 || rgba[index + 1] > 8 || rgba[index + 2] > 8 {
            non_black += 1;
        }
    }
    checked == 0 || non_black == 0
}

/// Encode a JPEG, optionally downscaling the longest side to `max_side`.
pub fn encode_jpeg(image: &CapturedImage, max_side: u32, quality: u8) -> Option<Vec<u8>> {
    let buffer = RgbaImage::from_raw(image.width, image.height, image.rgba.clone())?;
    let mut dynamic = DynamicImage::ImageRgba8(buffer);

    let longest = image.width.max(image.height);
    if max_side > 0 && longest > max_side {
        let scale = max_side as f32 / longest as f32;
        let width = ((image.width as f32 * scale).round() as u32).max(1);
        let height = ((image.height as f32 * scale).round() as u32).max(1);
        dynamic = dynamic.resize(width, height, image::imageops::FilterType::Triangle);
    }

    let rgb = dynamic.to_rgb8();
    let image = DynamicImage::ImageRgb8(rgb);
    let mut out = Vec::new();
    {
        let mut cursor = Cursor::new(&mut out);
        let mut encoder = JpegEncoder::new_with_quality(&mut cursor, quality);
        encoder.encode_image(&image).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_detection() {
        assert!(is_blank(&vec![0u8; 4 * 100]));
        let mut data = vec![0u8; 4 * 100];
        data[40] = 200;
        assert!(!is_blank(&data));
    }

    #[test]
    fn jpeg_encoding_has_magic_bytes() {
        let image = CapturedImage {
            width: 2,
            height: 2,
            rgba: vec![
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
            ],
        };
        let jpeg = encode_jpeg(&image, 1280, 80).expect("jpeg");
        assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);
    }
}
