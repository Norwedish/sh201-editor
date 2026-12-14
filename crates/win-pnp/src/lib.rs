//! The SH-201's device nodes, found through Windows' PnP API (the
//! Configuration Manager). A USB library sees the SH-201 only once it has a
//! driver. The PnP API also shows it without one, so the editor can offer
//! the WinUSB setup (`docs/design/winusb-setup.md`).
//!
//! This is the only crate in the workspace with unsafe code, and only in
//! its `cfgmgr` module: Windows' PnP API has no safe binding (the owner's
//! decision of 2026-12-14). Every unsafe block there holds one call and says
//! why it is sound. Outside Windows only the data types are here.

#[cfg(windows)]
#[allow(unsafe_code)]
mod cfgmgr;
mod node;

#[cfg(windows)]
pub use cfgmgr::{present_sh201_nodes, present_usb_nodes};
pub use node::{DeviceNode, Driver, PnpError, SH201_DEVICE_ID, is_sh201};
