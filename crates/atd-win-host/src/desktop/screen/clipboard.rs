use std::io;
use windows_sys::Win32::{
    Foundation::{GlobalFree, HWND},
    Graphics::Gdi::{BI_RGB, BITMAPINFOHEADER},
    System::{DataExchange::*, Memory::*},
};

const CF_DIB: u32 = 8;

pub(super) fn copy(owner: HWND, rgb: &[u8], width: i32, height: i32) -> io::Result<u32> {
    // capture::select supplies top-down RGB. CF_DIB uses a packed header
    // followed by bottom-up, DWORD-aligned BGRX rows.
    let header = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: width,
        biHeight: height,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..Default::default()
    };
    let count = rgb.len() / 3;
    // SAFETY: GlobalAlloc provides aligned space for the header and exactly
    // one DWORD per pixel. Only a successful SetClipboardData transfers ownership.
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, size_of_val(&header) + count * 4);
        if memory.is_null() {
            return Err(io::Error::last_os_error());
        }
        let ptr = GlobalLock(memory).cast::<BITMAPINFOHEADER>();
        if ptr.is_null() {
            let err = io::Error::last_os_error();
            GlobalFree(memory);
            return Err(err);
        }
        ptr.write(header);
        let mut pixels = ptr.add(1).cast::<[u8; 4]>();
        for row in rgb.chunks_exact(width as usize * 3).rev() {
            for &[r, g, b] in row.as_chunks::<3>().0 {
                pixels.write([b, g, r, 255]);
                pixels = pixels.add(1);
            }
        }
        GlobalUnlock(memory);
        if OpenClipboard(owner) == 0 {
            let err = io::Error::last_os_error();
            GlobalFree(memory);
            return Err(err);
        }
        let result = if EmptyClipboard() == 0 || SetClipboardData(CF_DIB, memory).is_null() {
            let err = io::Error::last_os_error();
            GlobalFree(memory);
            Err(err)
        } else {
            Ok(GetClipboardSequenceNumber())
        };
        CloseClipboard();
        result
    }
}
