//! Registry values are read once for upgrades. Startup registration remains
//! with the Windows shell and is never enabled by copying piu.json.
use atd_win_contracts::config;
use serde_json::{Value, json};
use std::{fs::File, io, ptr::null_mut};
use windows_sys::{
    Win32::{Foundation::*, System::Registry::*},
    core::w,
};

fn legacy(name: *const u16, kind: u32) -> io::Result<Option<Vec<u8>>> {
    let mut data = vec![0u8; 1024];
    let mut len = data.len() as u32;
    // SAFETY: names are NUL-terminated constants, len bounds the writable buffer.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Atd\\Win"),
            name,
            kind,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut len,
        )
    };
    match result {
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(None),
        ERROR_SUCCESS => {
            data.truncate(len as usize);
            Ok(Some(data))
        }
        _ => Err(io::Error::from_raw_os_error(result as i32)),
    }
}

fn number(name: *const u16) -> io::Result<u32> {
    Ok(legacy(name, RRF_RT_REG_DWORD)?
        .and_then(|v| v.try_into().ok())
        .map(u32::from_le_bytes)
        .unwrap_or_default())
}

pub(super) fn initialize() -> io::Result<()> {
    let done = config::local_dir()?.join("piu-desktop-migrated-v1");
    if done.try_exists()? {
        config::read()?;
        return Ok(());
    }
    let mut values = config::Settings::new();
    values.insert(
        "clipboardImport".into(),
        json!(number(w!("DisableClipboardImport"))? == 0),
    );
    values.insert(
        "modelRecommendations".into(),
        json!(number(w!("ModelRecommendations"))? == 1),
    );
    values.insert(
        "transparency".into(),
        json!(number(w!("Transparency"))?.min(204)),
    );
    values.insert("backupHotkey".into(), json!(number(w!("Hotkey"))?.min(2)));
    for (key, name) in [
        ("quickSize", w!("QuickSize")),
        ("workspaceSize", w!("WorkspaceSize")),
    ] {
        if let Some(bytes) = legacy(name, RRF_RT_REG_BINARY)?
            && let Ok(bytes) = <[u8; 8]>::try_from(bytes)
        {
            let (width, height) = bytes.split_at(4);
            values.insert(
                key.into(),
                json!([
                    i32::from_le_bytes(width.try_into().unwrap()),
                    i32::from_le_bytes(height.try_into().unwrap())
                ]),
            );
        }
    }
    if let Some(bytes) = legacy(w!("Shortcuts"), RRF_RT_REG_BINARY)?
        && let Ok(keys) = serde_json::from_slice(&bytes)
    {
        values.insert("shortcuts".into(), keys);
    }
    config::update(|settings| {
        for (key, value) in values {
            settings.entry(key).or_insert(value);
        }
    })?;
    File::create_new(done)?;
    Ok(())
}

pub(super) fn get(key: &str) -> Option<Value> {
    config::read().ok()?.remove(key)
}

pub(super) fn save(key: &str, value: Value) -> bool {
    config::update(|v| {
        v.insert(key.into(), value);
    })
    .is_ok()
}
