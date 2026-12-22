//! The RustyMind brain icon, shared by the window title bar and the tray.

use std::io::Cursor;

const ICON_PNG: &[u8] = include_bytes!("../../Assets/icon.png");

/// RGBA pixels of the icon, decoded once from the bundled PNG.
pub fn rgba() -> &'static (u32, u32, Vec<u8>) {
    static ICON: std::sync::OnceLock<(u32, u32, Vec<u8>)> =
        std::sync::OnceLock::new();

    ICON.get_or_init(|| decode().unwrap_or((0, 0, Vec::new())))
}

/// The icon for the window title bar and the taskbar.
pub fn window_icon() -> Option<iced::window::Icon> {
    let (width, height, rgba) = rgba();

    if *width == 0 || *height == 0 {
        return None;
    }

    iced::window::icon::from_rgba(rgba.clone(), *width, *height).ok()
}

fn decode() -> Option<(u32, u32, Vec<u8>)> {
    let decoder = png::Decoder::new(Cursor::new(ICON_PNG));
    let mut reader = decoder.read_info().ok()?;

    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    buffer.truncate(info.buffer_size());

    let channels = info.color_type.samples();
    let mut rgba =
        Vec::with_capacity(info.width as usize * info.height as usize * 4);

    for pixel in buffer.chunks_exact(channels) {
        match info.color_type {
            png::ColorType::Rgba => rgba.extend_from_slice(&pixel[..4]),
            png::ColorType::Rgb => {
                rgba.extend_from_slice(&pixel[..3]);
                rgba.push(255);
            }
            png::ColorType::GrayscaleAlpha => {
                let value = pixel[0];
                rgba.extend_from_slice(&[value, value, value, pixel[1]]);
            }
            png::ColorType::Grayscale => {
                let value = pixel[0];
                rgba.extend_from_slice(&[value, value, value, 255]);
            }
            png::ColorType::Indexed => return None,
        }
    }

    Some((info.width, info.height, rgba))
}

#[cfg(windows)]
pub use win::hicon;

#[cfg(windows)]
mod win {
    use std::mem::size_of;

    use windows_sys::Win32::Graphics::Gdi::{
        CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER,
        BI_RGB, DIB_RGB_COLORS, HBITMAP,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateIconIndirect, HICON, ICONINFO,
    };

    /// Builds the brain icon at the given size: a 32-bit DIB for the color and
    /// an all-zero bitmap for the mask, which `CreateIconIndirect` ignores
    /// where the color bitmap carries its own alpha channel.
    pub fn hicon(size: i32) -> Option<HICON> {
        let (width, height, rgba) = super::rgba();

        if *width == 0 || *height == 0 {
            return None;
        }

        let (width, height) = (*width as i32, *height as i32);
        let mut pixels = Vec::with_capacity(size as usize * size as usize * 4);

        // A 32-bpp DIB stores BGRA, and the shell treats icon bitmaps as
        // premultiplied, so swap red and blue and scale by alpha.
        for y in 0..size {
            for x in 0..size {
                let sx = x * width / size;
                let sy = y * height / size;
                let index = ((sy * width + sx) * 4) as usize;
                let alpha = rgba[index + 3] as u32;
                let scale = |value: u8| {
                    ((value as u32 * alpha + 127) / 255) as u8
                };
                pixels.extend_from_slice(&[
                    scale(rgba[index + 2]),
                    scale(rgba[index + 1]),
                    scale(rgba[index]),
                    alpha as u8,
                ]);
            }
        }

        unsafe { from_pixels(size, &pixels) }
    }

    unsafe fn from_pixels(size: i32, pixels: &[u8]) -> Option<HICON> {
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            // A negative height asks for top-down rows.
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = header;

        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let color = CreateDIBSection(
            std::ptr::null_mut(),
            &info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );

        if color.is_null() || bits.is_null() {
            return None;
        }

        std::ptr::copy_nonoverlapping(
            pixels.as_ptr(),
            bits.cast::<u8>(),
            pixels.len(),
        );

        let mask: HBITMAP = CreateBitmap(size, size, 1, 1, std::ptr::null());

        let icon_info = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&icon_info);

        DeleteObject(color);
        DeleteObject(mask);

        if icon.is_null() {
            None
        } else {
            Some(icon)
        }
    }
}
