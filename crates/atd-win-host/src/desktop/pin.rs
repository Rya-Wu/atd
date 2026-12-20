use super::*;
use std::{cell::RefCell, io::Write};
use windows_sys::Win32::UI::Controls::Dialogs::*;

const PIN: *const u16 = w!("Atd.Win.Pin");
const UNDO: usize = 1;
const SAVE: usize = 2;
const MAX_POINTS: usize = 32768;

struct Picture {
    width: i32,
    height: i32,
    pixels: Vec<u8>,
    strokes: Vec<Vec<POINT>>,
}

thread_local! {
    static PICTURE: RefCell<Option<Picture>> = const {RefCell::new(None)};
}

impl Picture {
    fn fit(&self, rect: &mut RECT) {
        rect.right = rect
            .right
            .min((rect.bottom * self.width / self.height).max(1));
        rect.bottom = rect
            .bottom
            .min((rect.right * self.height / self.width).max(1));
    }

    fn info(&self) -> BITMAPINFO {
        BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: self.width,
                biHeight: -self.height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn draw(&self, dc: HDC, width: i32, height: i32) -> io::Result<()> {
        // SAFETY: pixel allocation matches the top-down 32-bit DIB. Restore the
        // previous pen before destroying our own, including when drawing fails.
        unsafe {
            SetStretchBltMode(dc, HALFTONE);
            if StretchDIBits(
                dc,
                0,
                0,
                width,
                height,
                0,
                0,
                self.width,
                self.height,
                self.pixels.as_ptr().cast(),
                &self.info(),
                DIB_RGB_COLORS,
                SRCCOPY,
            ) <= 0
            {
                return Err(io::Error::last_os_error());
            }
            let pen = CreatePen(PS_SOLID, (3 * width / self.width).max(2), 0x00352ddd);
            if pen.is_null() {
                return Err(io::Error::last_os_error());
            }
            let old = SelectObject(dc, pen);
            let mut ok = !old.is_null();
            for stroke in &self.strokes {
                let points: Vec<_> = stroke
                    .iter()
                    .map(|p| POINT {
                        x: p.x * width / self.width,
                        y: p.y * height / self.height,
                    })
                    .collect();
                ok &= Polyline(dc, points.as_ptr(), points.len() as i32) != 0;
            }
            SelectObject(dc, old);
            DeleteObject(pen);
            if !ok {
                return Err(io::Error::other("GDI drawing failed"));
            }
        }
        Ok(())
    }

    fn encode(&self, out: &mut std::fs::File, bytes: &[u8]) -> io::Result<()> {
        let mut encoder = png::Encoder::new(out, self.width as u32, self.height as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header()?;
        let mut stream = writer.stream_writer()?;
        let mut row = Vec::with_capacity(self.width as usize * 3);
        for line in bytes.chunks_exact(self.width as usize * 4) {
            row.clear();
            for p in line.as_chunks::<4>().0 {
                row.extend([p[2], p[1], p[0]])
            }
            stream.write_all(&row)?;
        }
        stream.finish()?;
        writer.finish()?;
        Ok(())
    }

    fn export(&self, path: &std::path::Path) -> io::Result<()> {
        // SAFETY: the temporary bitmap owns bits through the synchronous encode.
        // Drawing is flushed before reading; every path releases GDI resources.
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return Err(io::Error::last_os_error());
            }
            let mut bits = null_mut();
            let bitmap =
                CreateDIBSection(dc, &self.info(), DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            let old = SelectObject(dc, bitmap);
            let result = (|| {
                if old.is_null() || bits.is_null() {
                    return Err(io::Error::last_os_error());
                }
                self.draw(dc, self.width, self.height)?;
                if GdiFlush() == 0 {
                    return Err(io::Error::last_os_error());
                }
                let bytes = std::slice::from_raw_parts(bits.cast::<u8>(), self.pixels.len());
                let mut out = std::fs::File::create_new(path)?;
                if let Err(error) = self.encode(&mut out, bytes).and_then(|_| out.sync_all()) {
                    drop(out);
                    let _ = std::fs::remove_file(path);
                    return Err(error);
                }
                Ok(())
            })();
            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
            result
        }
    }
}

fn save(hwnd: HWND) -> io::Result<()> {
    let mut path = vec![0u16; 32768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        lpstrFilter: w!("PNG\0*.png\0"),
        lpstrDefExt: w!("png"),
        Flags: OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_DONTADDTORECENT,
        ..Default::default()
    };
    // SAFETY: no image borrow crosses the modal dialog's nested message loop.
    if unsafe { GetSaveFileNameW(&mut dialog) } != 0 {
        let n = path
            .iter()
            .position(|&c| c == 0)
            .ok_or(io::ErrorKind::InvalidData)?;
        let name = String::from_utf16(&path[..n]).map_err(io::Error::other)?;
        PICTURE.with_borrow(|p| {
            p.as_ref()
                .ok_or(io::ErrorKind::NotFound)?
                .export(name.as_ref())
        })?;
    }
    Ok(())
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, key: WPARAM, data: LPARAM) -> LRESULT {
    // SAFETY: all window state belongs to this thread. Win32 calls that can
    // synchronously send window messages take place outside mutable borrows.
    unsafe {
        let mut rect = RECT::default();
        GetClientRect(hwnd, &mut rect);
        match msg {
            WM_NCDESTROY => {
                PICTURE.set(None);
                return DefWindowProcW(hwnd, msg, key, data);
            }
            WM_COMMAND if key == SAVE => {
                if let Err(error) = save(hwnd) {
                    alert(hwnd, &error.to_string())
                }
            }
            WM_COMMAND if key == UNDO => {
                if GetCapture() == hwnd {
                    ReleaseCapture();
                }
                PICTURE.with_borrow_mut(|state| {
                    if let Some(p) = state {
                        p.strokes.pop();
                    }
                });
                InvalidateRect(hwnd, null(), 0);
            }
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut paint);
                PICTURE.with_borrow(|state| {
                    if let Some(p) = state {
                        FillRect(dc, &rect, GetSysColorBrush(COLOR_BTNFACE));
                        p.fit(&mut rect);
                        let _ = p.draw(dc, rect.right, rect.bottom);
                    }
                });
                EndPaint(hwnd, &paint);
            }
            WM_LBUTTONDOWN | WM_MOUSEMOVE if rect.right > 0 && rect.bottom > 0 => {
                let start = msg == WM_LBUTTONDOWN;
                if !start && GetCapture() != hwnd {
                    return 0;
                }
                let changed = PICTURE.with_borrow_mut(|state| {
                    let Some(p) = state else { return false };
                    p.fit(&mut rect);
                    if p.strokes.iter().map(Vec::len).sum::<usize>() >= MAX_POINTS {
                        return false;
                    }
                    let x = (data as i16 as i32).clamp(0, rect.right - 1) * p.width / rect.right;
                    let y = ((data >> 16) as i16 as i32).clamp(0, rect.bottom - 1) * p.height
                        / rect.bottom;
                    if start {
                        if p.strokes.len() >= 128 {
                            return false;
                        }
                        p.strokes.push(vec![POINT { x, y }, POINT { x: x + 1, y }]);
                    } else if let Some(stroke) = p.strokes.last_mut() {
                        stroke.push(POINT { x, y })
                    } else {
                        return false;
                    }
                    true
                });
                if changed {
                    if start {
                        SetCapture(hwnd);
                    }
                    InvalidateRect(hwnd, null(), 0);
                } else if start {
                    alert(hwnd, tr("Undo a stroke to continue.", "请撤销笔画后继续。"));
                }
            }
            WM_LBUTTONUP => {
                if GetCapture() == hwnd {
                    ReleaseCapture();
                }
            }
            _ => return DefWindowProcW(hwnd, msg, key, data),
        }
        0
    }
}

pub fn show(mut rgb: Vec<u8>, width: i32, height: i32) -> io::Result<()> {
    if !(1..=32767).contains(&width)
        || !(1..=32767).contains(&height)
        || width * height > 4_000_000
        || rgb.len() != (width * height * 3) as usize
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if PICTURE.with_borrow(Option::is_some) {
        return Err(io::Error::other(tr(
            "Close the existing pin first.",
            "请先关闭现有贴图。",
        )));
    }
    rgb.reserve_exact((width * height) as usize);
    rgb.resize((width * height * 4) as usize, 0);
    for i in (0..(width * height) as usize).rev() {
        let bgr = [rgb[i * 3 + 2], rgb[i * 3 + 1], rgb[i * 3], 0];
        rgb[4 * i..4 * i + 4].copy_from_slice(&bgr);
    }
    // SAFETY: one window on the host UI thread. Its menu transfers to the window
    // on successful creation; the native title bar provides dragging and close.
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            hInstance: instance,
            lpszClassName: PIN,
            lpfnWndProc: Some(proc),
            hCursor: LoadCursorW(null_mut(), IDC_CROSS),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(io::Error::last_os_error());
        }
        let menu = CreateMenu();
        if menu.is_null() {
            return Err(io::Error::last_os_error());
        }
        for (id, title) in [
            (UNDO, tr("&Undo", "撤销(&U)")),
            (SAVE, tr("&Save PNG…", "另存 PNG(&S)…")),
        ] {
            AppendMenuW(menu, MF_STRING, id, wide(title).as_ptr());
        }
        let scale = (940.0 / width as f64).min(640.0 / height as f64).min(1.0);
        let style = WS_CAPTION | WS_SYSMENU;
        let mut rect = RECT {
            right: ((width as f64 * scale) as i32).max(240),
            bottom: ((height as f64 * scale) as i32).max(64),
            ..Default::default()
        };
        AdjustWindowRectEx(&mut rect, style, 1, WS_EX_TOPMOST);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            PIN,
            wide(tr("Atd · Draw on pin", "Atd · 拖动画笔标注")).as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            rect.right - rect.left,
            rect.bottom - rect.top,
            null_mut(),
            menu,
            instance,
            null(),
        );
        if hwnd.is_null() {
            let error = io::Error::last_os_error();
            DestroyMenu(menu);
            return Err(error);
        }
        PICTURE.set(Some(Picture {
            width,
            height,
            pixels: rgb,
            strokes: vec![],
        }));
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
    }
    Ok(())
}
