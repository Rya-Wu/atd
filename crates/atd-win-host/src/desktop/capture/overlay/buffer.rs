use super::*;

struct Buffer {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
}

thread_local! {
    static BUFFER:Cell<Option<Buffer>>=const{Cell::new(None)};
}

pub(super) fn start(h: HWND) {
    // Allocate only for this selection. Very large multi-monitor desktops use
    // the masked direct path instead of retaining an unbounded bitmap.
    // SAFETY: all handles are created, used and released on the overlay's thread.
    unsafe {
        let mut r = RECT::default();
        if GetClientRect(h, &mut r) == 0 || i64::from(r.right) * i64::from(r.bottom) > 10_000_000 {
            return;
        }
        let src = GetDC(h);
        if src.is_null() {
            return;
        }
        let dc = CreateCompatibleDC(src);
        let bitmap = CreateCompatibleBitmap(src, r.right, r.bottom);
        ReleaseDC(h, src);
        let previous = if dc.is_null() || bitmap.is_null() {
            null_mut()
        } else {
            SelectObject(dc, bitmap)
        };
        if previous.is_null() {
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            if !dc.is_null() {
                DeleteDC(dc);
            }
            return;
        }
        BUFFER.set(Some(Buffer {
            dc,
            bitmap,
            previous,
        }));
    }
}

pub(super) fn paint(target: HDC, r: &RECT, draw: impl Fn(HDC)) {
    let Some(buf) = BUFFER.take() else {
        draw(target);
        return;
    };
    draw(buf.dc);
    // SAFETY: the entire dirty rectangle is painted off screen before the one
    // copy to the layered popup. Both DCs are live for the duration of WM_PAINT.
    if unsafe {
        BitBlt(
            target,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            buf.dc,
            r.left,
            r.top,
            SRCCOPY,
        )
    } == 0
    {
        draw(target);
    }
    BUFFER.set(Some(buf));
}

pub(super) fn end() {
    if let Some(buf) = BUFFER.take() {
        // SAFETY: restore the stock bitmap before deleting the owned bitmap.
        unsafe {
            SelectObject(buf.dc, buf.previous);
            DeleteObject(buf.bitmap);
            DeleteDC(buf.dc);
        }
    }
}
