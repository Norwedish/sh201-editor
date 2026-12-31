//! The Windows calls: WinUSB for the SH-201, the Configuration Manager to
//! find it, and the priority of the sound's thread. This module holds the
//! only unsafe code of the crate. Each unsafe block does one operation.

pub mod device;
pub mod iso;
pub mod midi;
pub mod thread;
mod transfers;

use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::core::BOOL;

use crate::error::AudioError;

/// `Ok` if a call that returns a BOOL succeeded, or its error.
fn succeeded(result: BOOL, call: &'static str) -> Result<(), AudioError> {
    if result != 0 {
        Ok(())
    } else {
        Err(AudioError::from_code(call, last_error()))
    }
}

/// The error code of the Windows call just made on this thread.
fn last_error() -> u32 {
    // SAFETY: GetLastError only reads this thread's last error code.
    unsafe { GetLastError() }
}
