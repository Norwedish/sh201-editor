//! The WinUSB setup from the editor: it starts `sh201-usb-setup.exe` with a
//! UAC prompt and reports how it went (Task 17).

use std::path::{Path, PathBuf};

use serde::Serialize;
use usb_setup::plan::Outcome;

/// The setup helper, which is installed next to the editor.
const HELPER: &str = "sh201-usb-setup.exe";

/// How the USB setup went, for the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UsbSetup {
    Done,
    /// Done, but Windows needs a restart to finish.
    NeedsRestart,
    /// The helper found no SH-201 plugged in.
    NotFound,
    /// The SH-201 runs another driver, which the helper left alone.
    OtherDriver,
    /// The helper did not get administrator rights.
    NeedsAdmin,
    Failed,
    /// The user said no to the UAC prompt.
    #[cfg_attr(not(windows), allow(dead_code))]
    Declined,
    /// The helper is not next to the editor.
    #[cfg_attr(not(windows), allow(dead_code))]
    HelperMissing,
    /// Only Windows needs the setup.
    #[cfg_attr(windows, allow(dead_code))]
    NotWindows,
}

impl UsbSetup {
    /// The result behind the helper's exit code. A code that is not one of
    /// its own, such as from a crash, counts as failed.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn from_exit_code(code: u32) -> Self {
        match Outcome::from_exit_code(code) {
            Some(Outcome::Done) => Self::Done,
            Some(Outcome::NeedsRestart) => Self::NeedsRestart,
            Some(Outcome::NotFound) => Self::NotFound,
            Some(Outcome::OtherDriver) => Self::OtherDriver,
            Some(Outcome::NeedsAdmin) => Self::NeedsAdmin,
            // The setup never reports a setup still needed; only --check does.
            Some(Outcome::Failed | Outcome::Usage | Outcome::SetupNeeded) | None => Self::Failed,
        }
    }
}

/// Where the helper is, given the editor's own program.
#[cfg_attr(not(windows), allow(dead_code))]
fn helper_next_to(editor: &Path) -> PathBuf {
    editor.with_file_name(HELPER)
}

/// Starts the helper as administrator, which shows a UAC prompt, and waits
/// for it. It takes no arguments: it finds the SH-201 itself.
#[cfg(windows)]
fn run_setup() -> UsbSetup {
    let Ok(editor) = std::env::current_exe() else {
        return UsbSetup::HelperMissing;
    };
    let helper = helper_next_to(&editor);
    if !helper.is_file() {
        return UsbSetup::HelperMissing;
    }
    match win_pnp::run_elevated(&helper, "") {
        Ok(code) => UsbSetup::from_exit_code(code),
        Err(error) if error.is_cancelled() => UsbSetup::Declined,
        Err(_) => UsbSetup::Failed,
    }
}

#[cfg(not(windows))]
fn run_setup() -> UsbSetup {
    UsbSetup::NotWindows
}

/// Sets up USB access to the SH-201 (Windows). It waits for the user to
/// answer the UAC prompt, so it runs away from the main thread.
#[tauri::command]
pub async fn set_up_usb() -> Result<UsbSetup, String> {
    tauri::async_runtime::spawn_blocking(run_setup)
        .await
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_helpers_exit_codes() {
        assert_eq!(UsbSetup::from_exit_code(0), UsbSetup::Done);
        assert_eq!(UsbSetup::from_exit_code(2), UsbSetup::NeedsRestart);
        assert_eq!(UsbSetup::from_exit_code(3), UsbSetup::NotFound);
        assert_eq!(UsbSetup::from_exit_code(4), UsbSetup::OtherDriver);
        assert_eq!(UsbSetup::from_exit_code(5), UsbSetup::NeedsAdmin);
        assert_eq!(UsbSetup::from_exit_code(6), UsbSetup::Failed);
        // Wrong arguments, a code that only --check gives, and a crash.
        assert_eq!(UsbSetup::from_exit_code(1), UsbSetup::Failed);
        assert_eq!(UsbSetup::from_exit_code(7), UsbSetup::Failed);
        assert_eq!(UsbSetup::from_exit_code(0xC000_0005), UsbSetup::Failed);
    }

    #[test]
    fn the_helper_sits_next_to_the_editor() {
        assert_eq!(
            helper_next_to(Path::new("/install/sh201-editor.exe")),
            PathBuf::from("/install/sh201-usb-setup.exe")
        );
    }
}
