//! The WinUSB setup from the editor: it starts `sh201-usb-setup.exe` with a
//! UAC prompt to set it up (Task 17) or to undo it (Task 26a), and reports
//! how that went. It also lists the USB ports where the setup is, which
//! needs no administrator rights.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Manager};
use usb_setup::plan::{Outcome, UndoStep, undo_step};
use win_pnp::DeviceNode;

use crate::commands::Connection;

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

/// How the undo of the USB setup went, for the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UsbUndo {
    /// Removed, or there was no setup to remove.
    Done,
    /// Removed, but Windows needs a restart to finish.
    NeedsRestart,
    /// The helper did not get administrator rights.
    NeedsAdmin,
    Failed,
    /// The user said no to the UAC prompt.
    #[cfg_attr(not(windows), allow(dead_code))]
    Declined,
    /// The helper is not next to the editor.
    #[cfg_attr(not(windows), allow(dead_code))]
    HelperMissing,
    /// Only Windows has the setup.
    #[cfg_attr(windows, allow(dead_code))]
    NotWindows,
}

impl UsbUndo {
    /// The result behind the helper's exit code after `--undo`. Any other
    /// code, such as from a crash, counts as failed.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn from_exit_code(code: u32) -> Self {
        match Outcome::from_exit_code(code) {
            Some(Outcome::Done) => Self::Done,
            Some(Outcome::NeedsRestart) => Self::NeedsRestart,
            Some(Outcome::NeedsAdmin) => Self::NeedsAdmin,
            // The undo never reports the others.
            Some(
                Outcome::Failed
                | Outcome::Usage
                | Outcome::NotFound
                | Outcome::OtherDriver
                | Outcome::SetupNeeded,
            )
            | None => Self::Failed,
        }
    }
}

/// A USB port where Windows knows the SH-201.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsbPort {
    /// Such as `Port_#0002.Hub_#0002`, or the device node's ID when Windows
    /// knows no location.
    pub port: String,
    /// Whether the SH-201 is plugged in there now.
    pub plugged_in: bool,
}

/// The USB setup on this PC, for the editor's settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum UsbAccess {
    /// Only Windows needs the setup.
    #[cfg_attr(windows, allow(dead_code))]
    NotWindows,
    /// Windows' device list could not be read.
    #[cfg_attr(not(windows), allow(dead_code))]
    Unknown { detail: String },
    Windows {
        /// Where the setup made the SH-201 use WinUSB: the undo removes these.
        set_up: Vec<UsbPort>,
        /// Where another tool, such as Zadig, bound WinUSB: the undo leaves
        /// these alone.
        other_tool: Vec<UsbPort>,
    },
}

impl UsbAccess {
    /// The ports of the setup, from the SH-201's device nodes, in Windows'
    /// order. The undo decides the same way which nodes are its own.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn of(nodes: &[DeviceNode]) -> Self {
        let mut set_up = Vec::new();
        let mut other_tool = Vec::new();
        for node in nodes {
            let port = UsbPort {
                port: node
                    .location
                    .clone()
                    .unwrap_or_else(|| node.instance_id.clone()),
                plugged_in: node.present,
            };
            match undo_step(node) {
                UndoStep::Uninstall => set_up.push(port),
                UndoStep::OtherBinding(_) => other_tool.push(port),
                UndoStep::Nothing => {}
            }
        }
        Self::Windows { set_up, other_tool }
    }
}

/// Where the helper is, given the editor's own program.
#[cfg_attr(not(windows), allow(dead_code))]
fn helper_next_to(editor: &Path) -> PathBuf {
    editor.with_file_name(HELPER)
}

/// Why the helper did not run.
#[cfg(windows)]
enum Launch {
    /// The user said no to the UAC prompt.
    Declined,
    HelperMissing,
    Failed,
}

/// Starts the helper as administrator with `args`, which shows a UAC
/// prompt, and waits for its exit code.
#[cfg(windows)]
fn run_helper(args: &str) -> Result<u32, Launch> {
    let editor = std::env::current_exe().map_err(|_| Launch::HelperMissing)?;
    let helper = helper_next_to(&editor);
    if !helper.is_file() {
        return Err(Launch::HelperMissing);
    }
    win_pnp::run_elevated(&helper, args).map_err(|error| {
        if error.is_cancelled() {
            Launch::Declined
        } else {
            Launch::Failed
        }
    })
}

/// The setup takes no arguments: the helper finds the SH-201 itself.
#[cfg(windows)]
fn run_setup() -> UsbSetup {
    match run_helper("") {
        Ok(code) => UsbSetup::from_exit_code(code),
        Err(Launch::Declined) => UsbSetup::Declined,
        Err(Launch::HelperMissing) => UsbSetup::HelperMissing,
        Err(Launch::Failed) => UsbSetup::Failed,
    }
}

#[cfg(not(windows))]
fn run_setup() -> UsbSetup {
    UsbSetup::NotWindows
}

#[cfg(windows)]
fn run_undo() -> UsbUndo {
    match run_helper("--undo") {
        Ok(code) => UsbUndo::from_exit_code(code),
        Err(Launch::Declined) => UsbUndo::Declined,
        Err(Launch::HelperMissing) => UsbUndo::HelperMissing,
        Err(Launch::Failed) => UsbUndo::Failed,
    }
}

#[cfg(not(windows))]
fn run_undo() -> UsbUndo {
    UsbUndo::NotWindows
}

/// Every SH-201 node Windows knows, also of other ports, as the undo reads
/// them.
#[cfg(windows)]
fn read_usb_access() -> UsbAccess {
    win_pnp::all_sh201_nodes().map_or_else(
        |error| UsbAccess::Unknown {
            detail: error.to_string(),
        },
        |nodes| UsbAccess::of(&nodes),
    )
}

#[cfg(not(windows))]
fn read_usb_access() -> UsbAccess {
    UsbAccess::NotWindows
}

/// Sets up USB access to the SH-201 (Windows). It waits for the user to
/// answer the UAC prompt, so it runs away from the main thread.
#[tauri::command]
pub async fn set_up_usb() -> Result<UsbSetup, String> {
    tauri::async_runtime::spawn_blocking(run_setup)
        .await
        .map_err(|error| error.to_string())
}

/// Where the USB setup is on this PC (Windows), read without administrator
/// rights.
#[tauri::command]
pub async fn usb_access() -> Result<UsbAccess, String> {
    tauri::async_runtime::spawn_blocking(read_usb_access)
        .await
        .map_err(|error| error.to_string())
}

/// Undoes the USB setup (Windows) through a UAC prompt. A session over USB
/// ends first, because Windows cannot remove a device that the editor holds
/// open; any other session stays.
#[tauri::command]
pub async fn undo_usb_setup(app: AppHandle) -> Result<UsbUndo, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Connection>().end_usb_session();
        run_undo()
    })
    .await
    .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use win_pnp::Driver;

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
    fn reads_the_helpers_exit_codes_after_an_undo() {
        assert_eq!(UsbUndo::from_exit_code(0), UsbUndo::Done);
        assert_eq!(UsbUndo::from_exit_code(2), UsbUndo::NeedsRestart);
        assert_eq!(UsbUndo::from_exit_code(5), UsbUndo::NeedsAdmin);
        assert_eq!(UsbUndo::from_exit_code(6), UsbUndo::Failed);
        // Codes that the undo never gives, and a crash.
        for code in [1, 3, 4, 7, 0xC000_0005] {
            assert_eq!(UsbUndo::from_exit_code(code), UsbUndo::Failed);
        }
    }

    /// An SH-201 node at `port`, running `driver` from `driver_inf`.
    fn node(
        driver: Driver,
        driver_inf: Option<&str>,
        port: Option<&str>,
        present: bool,
    ) -> DeviceNode {
        DeviceNode {
            instance_id: r"USB\VID_0582&PID_00AD\5&2".to_string(),
            present,
            hardware_ids: vec![
                r"USB\VID_0582&PID_00AD&REV_0100".to_string(),
                r"USB\VID_0582&PID_00AD".to_string(),
            ],
            location: port.map(str::to_string),
            driver,
            driver_inf: driver_inf.map(str::to_string),
            problem: None,
        }
    }

    fn port(name: &str, plugged_in: bool) -> UsbPort {
        UsbPort {
            port: name.to_string(),
            plugged_in,
        }
    }

    #[test]
    fn lists_the_ports_of_the_setup_and_those_of_other_tools() {
        let here = node(
            Driver::WinUsb,
            Some("winusb.inf"),
            Some("Port_#0002.Hub_#0002"),
            true,
        );
        let before = node(
            Driver::WinUsb,
            Some("winusb.inf"),
            Some("Port_#0001.Hub_#0001"),
            false,
        );
        let zadig = node(
            Driver::WinUsb,
            Some("oem12.inf"),
            Some("Port_#0003.Hub_#0001"),
            true,
        );
        let no_driver = node(Driver::None, None, Some("Port_#0004.Hub_#0001"), true);
        let other = node(
            Driver::Other("usbaudio".to_string()),
            Some("oem3.inf"),
            Some("Port_#0005.Hub_#0001"),
            true,
        );
        assert_eq!(
            UsbAccess::of(&[here, zadig, no_driver, other, before]),
            UsbAccess::Windows {
                set_up: vec![
                    port("Port_#0002.Hub_#0002", true),
                    port("Port_#0001.Hub_#0001", false),
                ],
                other_tool: vec![port("Port_#0003.Hub_#0001", true)],
            }
        );
    }

    #[test]
    fn names_a_port_by_its_node_when_windows_knows_no_location() {
        let unplaced = node(Driver::WinUsb, Some("winusb.inf"), None, true);
        assert_eq!(
            UsbAccess::of(&[unplaced]),
            UsbAccess::Windows {
                set_up: vec![port(r"USB\VID_0582&PID_00AD\5&2", true)],
                other_tool: vec![],
            }
        );
    }

    #[test]
    fn finds_nothing_to_undo_without_a_setup() {
        assert_eq!(
            UsbAccess::of(&[node(Driver::None, None, Some("Port_#0002.Hub_#0002"), true)]),
            UsbAccess::Windows {
                set_up: vec![],
                other_tool: vec![],
            }
        );
    }

    #[test]
    fn the_helper_sits_next_to_the_editor() {
        assert_eq!(
            helper_next_to(Path::new("/install/sh201-editor.exe")),
            PathBuf::from("/install/sh201-usb-setup.exe")
        );
    }
}
