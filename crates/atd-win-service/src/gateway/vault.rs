use super::{Profile, Result};
use windows_sys::Win32::{Foundation::ERROR_NOT_FOUND, Security::Credentials::*};

fn target(id: u128) -> Vec<u16> {
    format!("AtdWin/Gateway/{id}")
        .encode_utf16()
        .chain([0])
        .collect()
}

pub(super) fn remove(id: u128) -> Result<()> {
    remove_credential(target(id))
}

pub(super) fn remove_credential(name: Vec<u16>) -> Result<()> {
    // SAFETY: target is NUL terminated and remains valid during the call.
    if unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0
        && std::io::Error::last_os_error().raw_os_error() != Some(ERROR_NOT_FOUND as i32)
    {
        return Err("Could not delete gateway credential".into());
    }
    Ok(())
}

pub(super) fn valid(key: &str) -> bool {
    !key.is_empty() && key.bytes().all(|c| c.is_ascii_graphic())
}

pub(super) fn write(profile: &Profile, id: u128, key: &str) -> Result<()> {
    if !valid(key) {
        return Err("Invalid gateway key".into());
    }
    write_credential(profile, target(id), key)
}

pub(super) fn write_credential(profile: &Profile, mut target: Vec<u16>, key: &str) -> Result<()> {
    if !valid(key) {
        return Err("Invalid credential".into());
    }
    let mut blob =
        serde_json::to_vec(&(profile.binding(), key)).map_err(|_| "Credential encoding failed")?;
    if blob.len() > 2560 {
        return Err("Gateway credential too large".into());
    }
    let cred = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        TargetName: target.as_mut_ptr(),
        CredentialBlob: blob.as_mut_ptr(),
        CredentialBlobSize: blob.len() as u32,
        ..Default::default()
    };
    // SAFETY: the credential and its owned buffers live until CredWriteW returns.
    if unsafe { CredWriteW(&cred, 0) } == 0 {
        return Err("Could not save gateway credential".into());
    }
    Ok(())
}

pub(super) fn read(profile: &Profile) -> Result<Option<String>> {
    let Some(id) = profile.credential else {
        return Ok(None);
    };
    read_credential(profile, target(id)).map(Some)
}

pub(super) fn read_credential(profile: &Profile, target: Vec<u16>) -> Result<String> {
    let mut cred = std::ptr::null_mut();
    // SAFETY: success yields a Windows-owned buffer released once after decoding.
    let decoded = unsafe {
        if CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut cred) == 0 {
            return Err("Missing gateway key. Enter it again.".into());
        }
        let data = if (*cred).CredentialBlob.is_null() {
            &[][..]
        } else {
            std::slice::from_raw_parts((*cred).CredentialBlob, (*cred).CredentialBlobSize as usize)
        };
        let parsed = serde_json::from_slice::<((String, String, String), String)>(data);
        CredFree(cred.cast());
        parsed
    };
    let ((url, header, prefix), key) = decoded.map_err(|_| "Unreadable gateway credential")?;
    if profile.binding() != (url.as_str(), header.as_str(), prefix.as_str()) || !valid(&key) {
        return Err("Gateway destination changed. Enter the key again.".into());
    }
    Ok(key)
}
