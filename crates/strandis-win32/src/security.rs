//! User-only directory ACL helper backed by a protected DACL.
//!
//! [`ensure_user_only_directory`] creates the directory if needed, resolves
//! the current user's SID from the process token, builds a single-ACE ACL for
//! that SID and applies it with `PROTECTED_DACL_SECURITY_INFORMATION` so
//! inherited entries are removed.

use crate::error::CaptureError;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, ERROR_SUCCESS, HANDLE, HLOCAL,
};
use windows_sys::Win32::Security::Authorization::{
    SetEntriesInAclW, SetNamedSecurityInfoW, EXPLICIT_ACCESS_W, NO_MULTIPLE_TRUSTEE, SET_ACCESS,
    SE_FILE_OBJECT, TRUSTEE_IS_SID, TRUSTEE_IS_USER, TRUSTEE_W,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenUser, ACL, DACL_SECURITY_INFORMATION,
    PROTECTED_DACL_SECURITY_INFORMATION, SUB_CONTAINERS_AND_OBJECTS_INHERIT, TOKEN_QUERY,
    TOKEN_USER,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// `FILE_ALL_ACCESS` (`STANDARD_RIGHTS_REQUIRED | SYNCHRONIZE | 0x1FF`).
const FILE_ALL_ACCESS: u32 = 0x001F_01FF;

struct TokenHandle(HANDLE);

impl Drop for TokenHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

fn security(stage: &'static str, code: u32) -> CaptureError {
    CaptureError::Security { stage, code }
}

/// Create `path` (and parents) and replace its DACL with a protected,
/// single-ACE entry granting the current user full access.
pub fn ensure_user_only_directory(path: &Path) -> Result<(), CaptureError> {
    std::fs::create_dir_all(path).map_err(|error| CaptureError::Io(error.to_string()))?;
    let absolute =
        std::path::absolute(path).map_err(|error| CaptureError::Io(error.to_string()))?;
    let wide: Vec<u16> = absolute
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut token: HANDLE = ptr::null_mut();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(security("OpenProcessToken", unsafe { GetLastError() }));
    }
    let token = TokenHandle(token);

    let mut length: u32 = 0;
    unsafe {
        GetTokenInformation(token.0, TokenUser, ptr::null_mut(), 0, &mut length);
    }
    if length == 0 {
        return Err(security("GetTokenInformation(size)", unsafe {
            GetLastError()
        }));
    }
    let mut words = vec![0u64; (length as usize).div_ceil(std::mem::size_of::<u64>())];
    let buffer = words.as_mut_ptr().cast::<core::ffi::c_void>();
    if unsafe { GetTokenInformation(token.0, TokenUser, buffer, length, &mut length) } == 0 {
        return Err(security("GetTokenInformation", unsafe { GetLastError() }));
    }
    let token_user = unsafe { &*words.as_ptr().cast::<TOKEN_USER>() };
    let sid = token_user.User.Sid;
    if sid.is_null() {
        return Err(security("TokenUser", 0));
    }

    let explicit = EXPLICIT_ACCESS_W {
        grfAccessPermissions: FILE_ALL_ACCESS,
        grfAccessMode: SET_ACCESS,
        grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
        Trustee: TRUSTEE_W {
            pMultipleTrustee: ptr::null_mut(),
            MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_USER,
            ptstrName: sid.cast::<u16>(),
        },
    };
    let mut new_acl: *mut ACL = ptr::null_mut();
    let result = unsafe { SetEntriesInAclW(1, &explicit, ptr::null(), &mut new_acl) };
    if result != ERROR_SUCCESS || new_acl.is_null() {
        if !new_acl.is_null() {
            unsafe { LocalFree(new_acl.cast::<core::ffi::c_void>() as HLOCAL) };
        }
        return Err(security("SetEntriesInAclW", result));
    }

    let result = unsafe {
        SetNamedSecurityInfoW(
            wide.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            ptr::null_mut(),
            ptr::null_mut(),
            new_acl,
            ptr::null(),
        )
    };
    unsafe {
        LocalFree(new_acl.cast::<core::ffi::c_void>() as HLOCAL);
    }
    if result != ERROR_SUCCESS {
        return Err(security("SetNamedSecurityInfoW", result));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_target(label: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir()
            .join(format!(
                "strandis-win32-{label}-{}-{nanos}",
                std::process::id()
            ))
            .join("nested")
    }

    #[test]
    fn ensure_user_only_directory_creates_and_reapplies_acl() {
        let target = temp_target("acl");
        ensure_user_only_directory(&target).expect("first application");
        assert!(target.is_dir());
        ensure_user_only_directory(&target).expect("idempotent second application");
        let marker = target.join("probe.txt");
        std::fs::write(&marker, b"ok").expect("current user can still write");
        assert_eq!(std::fs::read(&marker).expect("read back"), b"ok");
        let root = target.parent().expect("temp root").to_path_buf();
        let _ = std::fs::remove_file(&marker);
        let _ = std::fs::remove_dir_all(&root);
    }
}
