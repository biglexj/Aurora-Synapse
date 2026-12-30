//! Captura exclusiva del cliente de la ventana actual y desenfoque en RAM para fondos modales.

use gpui_kit::{RenderImage, Window};
use std::sync::Arc;

/// Captura y desenfoca síncronamente la ventana cliente para que el primer frame modal ya salga difuminado.
pub fn capture(window: &Window) -> Option<Arc<RenderImage>> {
    capture_client_downscaled(window).and_then(blur_downscaled)
}

/// Normaliza alfa y aplica desenfoque rápido en RAM sobre una captura ya reducida (en BGRA para GPUI).
fn blur_downscaled(mut small: image::RgbaImage) -> Option<Arc<RenderImage>> {
    let mut has_content = false;
    for pixel in small.pixels_mut() {
        has_content |= pixel[0] != 0 || pixel[1] != 0 || pixel[2] != 0;
        pixel[3] = 255;
    }
    if !has_content {
        return None;
    }

    let blurred = image::imageops::fast_blur(&small, 7.5);
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(blurred)])))
}

#[cfg(target_os = "windows")]
fn capture_client_downscaled(window: &Window) -> Option<image::RgbaImage> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::{
        Foundation::RECT,
        Graphics::Gdi::{
            BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS,
            DeleteDC, DeleteObject, GetDC, GetDIBits, HALFTONE, ReleaseDC, SRCCOPY, SelectObject,
            SetBrushOrgEx, SetStretchBltMode, StretchBlt,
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
        let sw = (w / 4).max(1);
        let sh = (h / 4).max(1);

        let dc = GetDC(hwnd);
        if dc.is_null() {
            return None;
        }
        let src_dc = CreateCompatibleDC(dc);
        if src_dc.is_null() {
            ReleaseDC(hwnd, dc);
            return None;
        }
        let src_bmp = CreateCompatibleBitmap(dc, w, h);
        if src_bmp.is_null() {
            DeleteDC(src_dc);
            ReleaseDC(hwnd, dc);
            return None;
        }
        let dst_dc = CreateCompatibleDC(dc);
        if dst_dc.is_null() {
            DeleteObject(src_bmp);
            DeleteDC(src_dc);
            ReleaseDC(hwnd, dc);
            return None;
        }
        let dst_bmp = CreateCompatibleBitmap(dc, sw, sh);
        if dst_bmp.is_null() {
            DeleteDC(dst_dc);
            DeleteObject(src_bmp);
            DeleteDC(src_dc);
            ReleaseDC(hwnd, dc);
            return None;
        }

        let old_src = SelectObject(src_dc, src_bmp);
        let printed = PrintWindow(hwnd, src_dc, 3) != 0;
        let result = if printed {
            let old_dst = SelectObject(dst_dc, dst_bmp);
            SetStretchBltMode(dst_dc, HALFTONE as i32);
            SetBrushOrgEx(dst_dc, 0, 0, core::ptr::null_mut());
            let stretched = StretchBlt(dst_dc, 0, 0, sw, sh, src_dc, 0, 0, w, h, SRCCOPY) != 0;
            SelectObject(dst_dc, old_dst);
            if stretched {
                let mut info: BITMAPINFO = core::mem::zeroed();
                info.bmiHeader.biSize = core::mem::size_of::<BITMAPINFOHEADER>() as u32;
                info.bmiHeader.biWidth = sw;
                info.bmiHeader.biHeight = -sh;
                info.bmiHeader.biPlanes = 1;
                info.bmiHeader.biBitCount = 32;
                let mut pixels = vec![0u8; sw as usize * sh as usize * 4];
                let rows = GetDIBits(
                    dst_dc,
                    dst_bmp,
                    0,
                    sh as u32,
                    pixels.as_mut_ptr().cast(),
                    &mut info,
                    DIB_RGB_COLORS,
                );
                (rows == sh)
                    .then(|| image::RgbaImage::from_raw(sw as u32, sh as u32, pixels))
                    .flatten()
            } else {
                None
            }
        } else {
            None
        };
        SelectObject(src_dc, old_src);

        DeleteObject(dst_bmp);
        DeleteDC(dst_dc);
        DeleteObject(src_bmp);
        DeleteDC(src_dc);
        ReleaseDC(hwnd, dc);
        result
    }
}

#[cfg(not(target_os = "windows"))]
fn capture_client_downscaled(_: &Window) -> Option<image::RgbaImage> {
    None
}

#[cfg(test)]
mod tests {
    use super::blur_downscaled;
    use gpui_kit::{DevicePixels, size};

    #[test]
    fn blur_downscaled_skips_all_black_frame() {
        let black = image::RgbaImage::new(16, 16);
        assert!(blur_downscaled(black).is_none());
    }

    #[test]
    fn blur_downscaled_produces_render_image_with_matching_size() {
        let frame = image::RgbaImage::from_pixel(32, 24, image::Rgba([20, 180, 160, 0]));
        let rendered = blur_downscaled(frame).expect("expected blurred render image");
        assert_eq!(rendered.size(0), size(DevicePixels(32), DevicePixels(24)));
    }
}
