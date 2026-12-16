//! Values of the current user in the registry. Nothing here needs privileges.

use std::io;
use std::path::Path;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_DWORD, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW,
    RegDeleteTreeW, RegGetValueW, RegSetKeyValueW,
};

use crate::pipe::instance;
use crate::{from_wide, wide};

/// Key under which Windows looks for the programs of the user. An isolated
/// instance has its own, that nobody looks at.
pub fn registry_root(isolated_home: Option<&Path>) -> String {
    match isolated_home {
        None => r"Software\Microsoft\Windows\CurrentVersion".into(),
        Some(home) => format!(r"Software\RheoIsolated-{}", instance(home)),
    }
}

/// A text. `None` if there is none.
pub fn registry_text(key: &str, name: &str) -> Option<String> {
    let (key, name) = (wide(key), wide(name));
    let mut buffer = [0u16; 1024];
    let mut size = size_of_val(&buffer) as u32;
    // SAFETY: the strings end in null, and `size` announces the one of the buffer.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    (result == 0).then(|| from_wide(&buffer))
}

/// The first byte of some data. `None` if there is none.
pub(crate) fn first_byte(key: &str, name: &str) -> Option<u8> {
    let (key, name) = (wide(key), wide(name));
    let mut buffer = [0u8; 64];
    let mut size = size_of_val(&buffer) as u32;
    // SAFETY: the strings end in null, and `size` announces the one of the buffer.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_BINARY,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    (result == 0 && size > 0).then_some(buffer[0])
}

/// Writes a text, creating its key if needed.
pub fn set_registry_text(key: &str, name: &str, text: &str) -> io::Result<()> {
    let data: Vec<u8> = wide(text).into_iter().flat_map(u16::to_le_bytes).collect();
    set(key, name, REG_SZ, &data)
}

/// Writes a number, creating its key if needed.
pub fn set_registry_number(key: &str, name: &str, number: u32) -> io::Result<()> {
    set(key, name, REG_DWORD, &number.to_le_bytes())
}

pub(crate) fn set(key: &str, name: &str, kind: u32, data: &[u8]) -> io::Result<()> {
    let (key, name) = (wide(key), wide(name));
    // SAFETY: the strings end in null, and the data goes with its size.
    check(unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            kind,
            data.as_ptr().cast(),
            data.len() as u32,
        )
    })
}

/// Removes a value. It is fine if it does not exist.
pub fn remove_registry_value(key: &str, name: &str) -> io::Result<()> {
    let (key, name) = (wide(key), wide(name));
    // SAFETY: the strings end in null.
    check(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) })
}

/// Removes a key with everything in it. It is fine if it does not exist.
pub fn remove_registry_key(key: &str) -> io::Result<()> {
    if key.trim().is_empty() {
        // It would mean everything that the user has.
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let key = wide(key);
    // SAFETY: the string ends in null.
    check(unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key.as_ptr()) })
}

fn check(result: u32) -> io::Result<()> {
    match result {
        0 | ERROR_FILE_NOT_FOUND => Ok(()),
        error => Err(io::Error::from_raw_os_error(error as i32)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_written_read_and_removed_without_a_trace() {
        let home = std::env::temp_dir().join(format!("registry-{}", std::process::id()));
        let key = registry_root(Some(&home));
        assert!(key.starts_with(r"Software\RheoIsolated-"));
        assert_eq!(registry_text(&key, "name"), None);
        set_registry_text(&key, "name", "ñ \"a b\"").unwrap();
        assert_eq!(registry_text(&key, "name").unwrap(), "ñ \"a b\"");
        set_registry_number(&key, "number", 7).unwrap();
        assert_eq!(registry_text(&key, "number"), None);
        remove_registry_value(&key, "name").unwrap();
        remove_registry_value(&key, "name").unwrap();
        assert_eq!(registry_text(&key, "name"), None);
        remove_registry_key(&key).unwrap();
        remove_registry_key(&key).unwrap();
        assert!(remove_registry_key(" ").is_err());
    }
}
