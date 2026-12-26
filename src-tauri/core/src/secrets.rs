//! Keeps the Google key in Windows Credential Manager, encrypted for this Windows account. It is never written to
//! the settings, the database or a log, and the window can set or delete it but never read it.
use std::ptr::null_mut;
use windows_sys::Win32::Security::Credentials::{
    CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn save(name: &str, key: &str) -> Result<(), String> {
    let key = key.trim();
    if !(20..=300).contains(&key.len()) || !key.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("That doesn't look like a Google key. Copy the whole key and paste it again.".into());
    }
    let (mut target, mut user) = (wide(name), wide("JARVIS"));
    let mut credential: CREDENTIALW = unsafe { std::mem::zeroed() };
    credential.Type = CRED_TYPE_GENERIC;
    credential.TargetName = target.as_mut_ptr();
    credential.UserName = user.as_mut_ptr();
    credential.CredentialBlob = key.as_ptr().cast_mut();
    credential.CredentialBlobSize = key.len() as u32;
    credential.Persist = CRED_PERSIST_LOCAL_MACHINE;
    if unsafe { CredWriteW(&credential, 0) } == 0 {
        return Err("Windows would not store the key.".into());
    }
    (read(name).as_deref() == Some(key)).then_some(()).ok_or("Windows did not store the key correctly.".into())
}

pub fn read(name: &str) -> Option<String> {
    let target = wide(name);
    let mut found: *mut CREDENTIALW = null_mut();
    if unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) } == 0 {
        return None;
    }
    unsafe {
        let blob = std::slice::from_raw_parts((*found).CredentialBlob, (*found).CredentialBlobSize as usize).to_vec();
        CredFree(found.cast());
        String::from_utf8(blob).ok()
    }
}

/// Deletes the key. Returns an error only if one is still there afterwards.
pub fn forget(name: &str) -> Result<(), String> {
    let target = wide(name);
    unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
    if read(name).is_none() { Ok(()) } else { Err("Windows would not delete the key.".into()) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_key_is_kept_replaced_and_deleted() {
        let name = format!("JARVIS test key {}", std::process::id());
        for bad in ["", "short", "has a space in the middle of it", "ключ-ключ-ключ-ключ-ключ"] {
            assert!(super::save(&name, bad).is_err(), "{bad}");
        }
        assert_eq!(super::read(&name), None);
        super::save(&name, "  first-pretend-key-0000000 \n").unwrap();
        super::save(&name, "second-pretend-key-000000").unwrap();
        assert_eq!(super::read(&name).as_deref(), Some("second-pretend-key-000000"));
        super::forget(&name).unwrap();
        super::forget(&name).unwrap();
        assert_eq!(super::read(&name), None);
    }
}
