//! The SH-201's device nodes, through Windows' PnP API. A USB library sees
//! the SH-201 only once it has a driver. The PnP API also shows it without
//! one, so the editor can offer the WinUSB setup, and the setup helper can
//! install Windows' own WinUSB driver on it and undo that again
//! (`docs/design/winusb-setup.md`). The editor starts the helper through a
//! UAC prompt with `run_elevated`.
//!
//! This is the only crate in the workspace with unsafe code, and only in
//! its `sys` module: Windows' PnP API has no safe binding (the owner's
//! decision of 2026-12-14). Every unsafe block there holds one call and says
//! why it is sound. Outside Windows only the data types are here.

mod node;
#[cfg(windows)]
#[allow(unsafe_code)]
mod sys;

pub use node::{DeviceNode, Driver, PnpError, SH201_DEVICE_ID, is_sh201};
#[cfg(windows)]
pub use sys::cfgmgr::scan_for_hardware_changes;
#[cfg(windows)]
pub use sys::setupapi::{Done, DriverInfo, install_winusb, uninstall_device, winusb_driver};
#[cfg(windows)]
pub use sys::shell::run_elevated;

/// The SH-201 device nodes that are plugged in, with or without a driver.
#[cfg(windows)]
pub fn present_sh201_nodes() -> Result<Vec<DeviceNode>, PnpError> {
    Ok(only_sh201(sys::cfgmgr::usb_nodes(true)?))
}

/// Every SH-201 device node that Windows knows, also those of USB ports the
/// SH-201 is not plugged into now.
#[cfg(windows)]
pub fn all_sh201_nodes() -> Result<Vec<DeviceNode>, PnpError> {
    Ok(only_sh201(sys::cfgmgr::usb_nodes(false)?))
}

/// Every USB device node that is plugged in, for diagnostics.
#[cfg(windows)]
pub fn present_usb_nodes() -> Result<Vec<DeviceNode>, PnpError> {
    sys::cfgmgr::usb_nodes(true)
}

#[cfg(windows)]
fn only_sh201(mut nodes: Vec<DeviceNode>) -> Vec<DeviceNode> {
    nodes.retain(|node| is_sh201(&node.instance_id));
    nodes
}
