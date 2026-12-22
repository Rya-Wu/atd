use super::*;
use std::cell::RefCell;
use windows_sys::Win32::UI::Controls::{
    DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_CHECKED, ODS_DISABLED, ODS_GRAYED, ODS_SELECTED,
    ODT_MENU,
};

thread_local! {
    static LABELS: RefCell<Vec<(u32, Vec<u16>)>> = const { RefCell::new(Vec::new()) };
}

pub fn prepare(menu: HMENU) {
    // SAFETY: the menu belongs to this UI thread. Preserve native strings and
    // command IDs while overriding the visual presentation for this tracking loop.
    unsafe {
        use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
        let mut contrast = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        if SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            (&raw mut contrast).cast(),
            0,
        ) != 0
            && contrast.dwFlags & HCF_HIGHCONTRASTON != 0
        {
            return;
        }
        let mut labels = Vec::new();
        for i in 0..GetMenuItemCount(menu) as u32 {
            let mut text = vec![0u16; 256];
            let len = GetMenuStringW(menu, i, text.as_mut_ptr(), 256, MF_BYPOSITION);
            if len <= 0 {
                continue;
            }
            text.truncate(len as usize);
            let id = GetMenuItemID(menu, i as i32);
            let info = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_FTYPE,
                fType: MFT_OWNERDRAW,
                ..Default::default()
            };
            if SetMenuItemInfoW(menu, i, 1, &info) != 0 {
                labels.push((id, text));
            }
        }
        LABELS.replace(labels);
    }
}

pub fn finish() {
    LABELS.replace(Vec::new());
}

pub unsafe fn render(h: HWND, msg: u32, param: LPARAM) -> bool {
    if param == 0 {
        return false;
    }
    let px = |n| frame::pixels(h, n);
    // SAFETY: the window procedure forwards only menu measure/draw messages
    // and the associated structures are live until this callback returns.
    unsafe {
        if msg == WM_MEASUREITEM {
            let item = &mut *(param as *mut MEASUREITEMSTRUCT);
            if item.CtlType != ODT_MENU
                || !LABELS.with_borrow(|v| v.iter().any(|(id, _)| *id == item.itemID))
            {
                return false;
            }
            item.itemWidth = px(268) as u32;
            item.itemHeight = px(if item.itemID == 0 { 29 } else { 36 }) as u32;
            return true;
        }
        let item = &*(param as *const DRAWITEMSTRUCT);
        if item.CtlType != ODT_MENU {
            return false;
        }
        let Some((_, label)) =
            LABELS.with_borrow(|v| v.iter().find(|(id, _)| *id == item.itemID).cloned())
        else {
            return false;
        };
        let dc = item.hDC;
        let saved = SaveDC(dc);
        if saved == 0 {
            return false;
        }
        let disabled = item.itemState & (ODS_DISABLED | ODS_GRAYED) != 0;
        let selected = !disabled && item.itemState & ODS_SELECTED != 0;
        let mut rect = item.rcItem;
        let brush = GetStockObject(DC_BRUSH);
        SetDCBrushColor(dc, 0xffffff);
        FillRect(dc, &rect, brush);
        if selected {
            SelectObject(dc, brush);
            SelectObject(dc, GetStockObject(NULL_PEN));
            SetDCBrushColor(dc, 0xf2f2f2);
            RoundRect(
                dc,
                rect.left + px(4),
                rect.top + px(1),
                rect.right - px(4),
                rect.bottom - px(1),
                px(14),
                px(14),
            );
        }
        let font = CreateFontW(
            -px(if disabled { 12 } else { 14 }),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET.into(),
            0,
            0,
            CLEARTYPE_QUALITY.into(),
            0,
            w!("Microsoft YaHei UI"),
        );
        SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(
            dc,
            if disabled {
                0x707070
            } else if item.itemID == EXIT as u32 {
                0x3623b4
            } else {
                0x242424
            },
        );
        let flags = DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;
        rect.left += px(28);
        rect.right -= px(13);
        DrawTextW(dc, label.as_ptr(), label.len() as i32, &mut rect, flags);
        if item.itemState & ODS_CHECKED != 0 {
            rect.left = item.rcItem.left + px(10);
            DrawTextW(dc, w!("✓"), 1, &mut rect, flags);
        }
        RestoreDC(dc, saved);
        DeleteObject(font);
        true
    }
}
