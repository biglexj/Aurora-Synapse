//! Captura exclusiva del cliente de la ventana actual y desenfoque en RAM para fondos modales.

use gpui_kit::{Image, ImageFormat, Window};
use std::sync::Arc;

pub fn capture(window: &Window) -> Option<Arc<Image>> {
    let image = capture_client(window)?;
    let small = image::imageops::resize(
        &image,
        (image.width() / 4).max(1),
        (image.height() / 4).max(1),
        image::imageops::FilterType::Triangle,
    );
    let blurred = image::imageops::blur(&small, 7.5);
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(blurred)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .ok()?;
    Some(Arc::new(Image::from_bytes(
        ImageFormat::Png,
        bytes.into_inner(),
    )))
}

#[cfg(target_os = "windows")]
fn capture_client(window: &Window) -> Option<image::RgbaImage> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::{
        Foundation::RECT,
        Graphics::Gdi::{
            BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS,
            DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject,
        },
        Storage::Xps::PrintWindow,
        UI::WindowsAndMessaging::GetClientRect,
    };

    let Ok(RawWindowHandle::Win32(handle)) = HasWindowHandle::window_handle(window).map(|h| h.as_raw()) else {
        return None;
    };
    let hwnd = handle.hwnd.get() as *mut core::ffi::c_void;
    unsafe {
        let mut rect: RECT = core::mem::zeroed();
        if GetClientRect(hwnd, &mut rect) == 0 {
            return None;
        }
        let (w, h) = (rect.right, rect.bottom);
        if w <= 0 || h <= 0 || w > 16384 || h > 16384 {
            return None;
        }
        let dc = GetDC(hwnd);
        if dc.is_null() {
            return None;
        }
        let memory = CreateCompatibleDC(dc);
        if memory.is_null() {
            ReleaseDC(hwnd, dc);
            return None;
        }
        let bitmap = CreateCompatibleBitmap(dc, w, h);
        if bitmap.is_null() {
            DeleteDC(memory);
            ReleaseDC(hwnd, dc);
            return None;
        }
        let old = SelectObject(memory, bitmap);
        let printed = PrintWindow(hwnd, memory, 3) != 0;
        SelectObject(memory, old);
        let result = if printed {
            let mut info: BITMAPINFO = core::mem::zeroed();
            info.bmiHeader.biSize = core::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w;
            info.bmiHeader.biHeight = -h;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut pixels = vec![0u8; w as usize * h as usize * 4];
            let rows = GetDIBits(
                memory,
                bitmap,
                0,
                h as u32,
                pixels.as_mut_ptr().cast(),
                &mut info,
                DIB_RGB_COLORS,
            );
            if rows == h && pixels.chunks_exact(4).any(|p| p[0] != 0 || p[1] != 0 || p[2] != 0) {
                for pixel in pixels.chunks_exact_mut(4) {
                    pixel.swap(0, 2);
                    pixel[3] = 255;
                }
                image::RgbaImage::from_raw(w as u32, h as u32, pixels)
            } else {
                None
            }
        } else {
            None
        };
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(hwnd, dc);
        result
    }
}

#[cfg(not(target_os = "windows"))]
fn capture_client(_: &Window) -> Option<image::RgbaImage> {
    None
}
