//! Starting a program as administrator, through a UAC prompt, the way the
//! editor starts the setup helper.

use std::mem::size_of;
use std::path::Path;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{
    SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    ShellExecuteExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

use super::{last_error, succeeded, wide, wide_os};
use crate::node::PnpError;

/// Starts `program` with `arguments` as administrator, which shows a UAC
/// prompt, waits until it ends, and returns its exit code. Its console stays
/// hidden. When the user says no to the prompt, the error is
/// [`PnpError::is_cancelled`].
///
/// COM is not initialised first: starting an .exe uses no Shell extension.
pub fn run_elevated(program: &Path, arguments: &str) -> Result<u32, PnpError> {
    let verb = wide("runas");
    let file = wide_os(program.as_os_str());
    let parameters = wide(arguments);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // Keep the process handle, finish before returning (this thread has
        // no message loop), and show no error dialog: the caller reports.
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: verb.as_ptr(),
        lpFile: file.as_ptr(),
        lpParameters: parameters.as_ptr(),
        nShow: SW_HIDE,
        ..Default::default()
    };
    // SAFETY: `info` has its cbSize set, and its strings are NUL-terminated
    // UTF-16 that outlive the call.
    let started = unsafe { ShellExecuteExW(&mut info) };
    succeeded(started, "ShellExecuteExW")?;
    let process = Process(info.hProcess);
    if process.0.is_null() {
        // No process was started, so there is no exit code to wait for.
        return Err(PnpError::Windows {
            call: "ShellExecuteExW",
            code: 0,
        });
    }
    // SAFETY: `process.0` is the open process handle from ShellExecuteExW.
    let waited = unsafe { WaitForSingleObject(process.0, INFINITE) };
    if waited != WAIT_OBJECT_0 {
        return Err(last_error("WaitForSingleObject"));
    }
    let mut code = 0;
    // SAFETY: as above, and `code` is a u32 to write to that outlives the
    // call.
    let read = unsafe { GetExitCodeProcess(process.0, &mut code) };
    succeeded(read, "GetExitCodeProcess")?;
    Ok(code)
}

/// A process handle, closed when dropped.
struct Process(HANDLE);

impl Drop for Process {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the handle came from ShellExecuteExW, and only this drop
            // closes it.
            let _closed = unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program that is not there fails before any UAC prompt, and without
    /// an error dialog.
    #[test]
    fn a_missing_program_fails_without_a_prompt() {
        let program = Path::new(r"C:\sh201-editor-test\no-such-program.exe");
        let error = run_elevated(program, "").unwrap_err();
        assert!(matches!(
            error,
            PnpError::Windows {
                call: "ShellExecuteExW",
                ..
            }
        ));
        assert!(!error.is_cancelled());
    }
}
