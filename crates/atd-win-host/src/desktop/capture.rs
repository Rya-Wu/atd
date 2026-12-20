use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
mod overlay;

pub fn select() -> io::Result<Option<(Vec<u8>, i32, i32)>> {
    // SAFETY: the temporary window and screen read must agree on physical
    // pixels, including monitors whose scaling differs from the primary one.
    let previous =
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let result = read_selection();
    if !previous.is_null() {
        // SAFETY: only this thread set the context above.
        unsafe {
            SetThreadDpiAwarenessContext(previous);
        }
    }
    result
}

fn read_selection() -> io::Result<Option<(Vec<u8>, i32, i32)>> {
    let Some(area) = overlay::select()? else {
        return Ok(None);
    };
    let width = area.right - area.left;
    let height = area.bottom - area.top;
    if width <= 0 || height <= 0 {
        return Ok(None);
    }
    if i64::from(width) * i64::from(height) > 4_000_000 {
        return Err(io::Error::other(tr(
            "Select a smaller area (4 MP maximum).",
            "请缩小选区，最多 400 万像素。",
        )));
    }
    let pixels = acquire(area, width, height)?;
    Ok(Some((pixels, width, height)))
}

pub fn encode(pixels: &[u8], width: i32, height: i32) -> io::Result<String> {
    let mut encoded = Vec::new();
    let mut encoder = png::Encoder::new(&mut encoded, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(pixels)?;
    writer.finish()?;
    if encoded.len() > 4_000_000 {
        return Err(io::Error::other(tr(
            "The image exceeds 4 MB. Select a smaller area.",
            "图片超过 4 MB，请缩小选区。",
        )));
    }
    Ok(STANDARD.encode(encoded))
}

fn acquire(area: RECT, width: i32, height: i32) -> io::Result<Vec<u8>> {
    // SAFETY: the DIB lives until the selected pixels have been copied. Both DCs
    // and the bitmap are released on success, cancellation or GDI failure.
    unsafe {
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let old = SelectObject(dc, bitmap);
        let result = if dc.is_null()
            || screen.is_null()
            || old.is_null()
            || bits.is_null()
            || BitBlt(
                dc,
                0,
                0,
                width,
                height,
                screen,
                area.left,
                area.top,
                SRCCOPY | CAPTUREBLT,
            ) == 0
            || GdiFlush() == 0
        {
            Err(io::Error::last_os_error())
        } else {
            let source =
                std::slice::from_raw_parts(bits.cast::<u8>(), (width * height * 4) as usize);
            let mut rgb = Vec::with_capacity((width * height * 3) as usize);
            for pixel in source.as_chunks::<4>().0 {
                rgb.extend([pixel[2], pixel[1], pixel[0]]);
            }
            Ok(rgb)
        };
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
        result
    }
}
