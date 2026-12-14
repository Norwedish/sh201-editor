//! The Windows calls: the Configuration Manager (`cfgmgr32.dll`), SetupAPI
//! (`setupapi.dll`, `newdev.dll`), and the Shell for the UAC prompt. This
//! module holds the only unsafe code in the workspace. Each unsafe block
//! makes one call, with pointers to memory that the calling function owns
//! and that outlives the call.

pub mod cfgmgr;
pub mod setupapi;
pub mod shell;

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;

use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::core::BOOL;

use crate::node::PnpError;

/// A NUL-terminated UTF-16 copy of `text`, for the W functions.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// A NUL-terminated copy of a path or other OS string, exactly as Windows
/// spells it.
fn wide_os(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

/// `Ok` if a call that returns a BOOL succeeded, or its error.
fn succeeded(result: BOOL, call: &'static str) -> Result<(), PnpError> {
    if result != 0 {
        Ok(())
    } else {
        Err(last_error(call))
    }
}

/// The error of the Windows call just made on this thread.
fn last_error(call: &'static str) -> PnpError {
    // SAFETY: GetLastError only reads this thread's last error code.
    let code = unsafe { GetLastError() };
    PnpError::Windows { call, code }
}
