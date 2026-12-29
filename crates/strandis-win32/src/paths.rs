//! Known Windows folder lookups used to anchor per-user app data.

use crate::error::CaptureError;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::ptr;
use std::slice;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell::{
    FOLDERID_LocalAppData, FOLDERID_RoamingAppData, SHGetKnownFolderPath,
};

const KF_FLAG_DEFAULT: u32 = 0;

fn known_folder(
    folder: &windows_sys::core::GUID,
    name: &'static str,
) -> Result<PathBuf, CaptureError> {
    let mut path_ptr: *mut u16 = ptr::null_mut();
    let hr =
        unsafe { SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, ptr::null_mut(), &mut path_ptr) };
    if hr < 0 || path_ptr.is_null() {
        if !path_ptr.is_null() {
            unsafe { CoTaskMemFree(path_ptr.cast()) };
        }
        return Err(CaptureError::KnownFolder {
            folder: name,
            code: hr as u32,
        });
    }
    let mut len = 0usize;
    while len < 32_768 && unsafe { *path_ptr.add(len) } != 0 {
        len += 1;
    }
    let units = unsafe { slice::from_raw_parts(path_ptr, len) };
    let path = PathBuf::from(OsString::from_wide(units));
    unsafe { CoTaskMemFree(path_ptr.cast()) };
    Ok(path)
}

/// Current user's `LocalAppData` known folder (`FOLDERID_LocalAppData`).
pub fn known_folder_local_app_data() -> Result<PathBuf, CaptureError> {
    known_folder(&FOLDERID_LocalAppData, "LocalAppData")
}

/// Current user's `RoamingAppData` known folder (`FOLDERID_RoamingAppData`).
pub fn known_folder_roaming_app_data() -> Result<PathBuf, CaptureError> {
    known_folder(&FOLDERID_RoamingAppData, "RoamingAppData")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_app_data_folders_are_absolute_and_distinct() {
        let local = known_folder_local_app_data().expect("local app data known folder");
        let roaming = known_folder_roaming_app_data().expect("roaming app data known folder");
        assert!(local.is_absolute(), "local path {local:?} must be absolute");
        assert!(
            roaming.is_absolute(),
            "roaming path {roaming:?} must be absolute"
        );
        assert_ne!(local, roaming);
        assert!(local.components().count() > 1);
        assert!(roaming.components().count() > 1);
    }
}
