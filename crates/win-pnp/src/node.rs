//! What the PnP API reports about a device node, and the parts of reading it
//! that need no Windows call.

use std::fmt;

/// The SH-201's device ID: its hardware ID without the revision.
pub const SH201_DEVICE_ID: &str = r"USB\VID_0582&PID_00AD";

/// The service name of Windows' WinUSB driver.
const WINUSB_SERVICE: &str = "WinUSB";

/// A device node, as the PnP API reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceNode {
    /// Such as `USB\VID_0582&PID_00AD\8&1B878445&0&2`. The part after the
    /// last backslash depends on the USB port.
    pub instance_id: String,
    /// Where it is plugged in, such as `Port_#0002.Hub_#0002`.
    pub location: Option<String>,
    pub driver: Driver,
    /// Windows' problem code, if the node has one. 28 means that no driver
    /// is installed.
    pub problem: Option<u32>,
}

/// The driver a device node runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Driver {
    None,
    WinUsb,
    /// Another driver, by its service name.
    Other(String),
}

impl Driver {
    /// The driver behind a node's service name.
    pub fn from_service(service: Option<&str>) -> Self {
        match service {
            None | Some("") => Self::None,
            Some(name) if name.eq_ignore_ascii_case(WINUSB_SERVICE) => Self::WinUsb,
            Some(name) => Self::Other(name.to_string()),
        }
    }
}

/// Whether a device instance ID belongs to an SH-201: the part before the
/// last backslash must be exactly the SH-201's device ID. That leaves out
/// other Roland devices, and the interfaces of a composite device.
pub fn is_sh201(instance_id: &str) -> bool {
    instance_id
        .rsplit_once('\\')
        .is_some_and(|(device, _)| device.eq_ignore_ascii_case(SH201_DEVICE_ID))
}

/// A Configuration Manager call that failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PnpError {
    pub call: &'static str,
    /// The `CONFIGRET` code it returned.
    pub code: u32,
}

impl fmt::Display for PnpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} failed (CONFIGRET {})", self.call, self.code)
    }
}

impl std::error::Error for PnpError {}

/// The strings of a list in which each one ends with a NUL and an empty
/// string ends the list, as the device ID list comes back.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn string_list(units: &[u16]) -> Vec<String> {
    units
        .split(|&unit| unit == 0)
        .take_while(|part| !part.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

/// The string up to its first NUL, as a property comes back.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn string_until_nul(units: &[u16]) -> String {
    let end = units
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_the_sh201_by_its_device_id() {
        assert!(is_sh201(r"USB\VID_0582&PID_00AD\8&1B878445&0&2"));
        assert!(is_sh201(r"usb\vid_0582&pid_00ad\5&2"));
    }

    #[test]
    fn ignores_other_devices_and_interfaces() {
        assert!(!is_sh201(r"USB\VID_0582&PID_00AE\8&1B878445&0&2"));
        assert!(!is_sh201(r"USB\VID_0582&PID_00AD&MI_02\8&1B878445&0&2"));
        assert!(!is_sh201(r"HID\VID_0582&PID_00AD\8&1B878445&0&2"));
        assert!(!is_sh201(r"USB\VID_0582&PID_00AD"));
        assert!(!is_sh201(""));
    }

    #[test]
    fn sorts_service_names_into_drivers() {
        assert_eq!(Driver::from_service(None), Driver::None);
        assert_eq!(Driver::from_service(Some("")), Driver::None);
        assert_eq!(Driver::from_service(Some("WinUSB")), Driver::WinUsb);
        assert_eq!(Driver::from_service(Some("winusb")), Driver::WinUsb);
        assert_eq!(
            Driver::from_service(Some("usbaudio")),
            Driver::Other("usbaudio".to_string())
        );
    }

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn splits_a_list_of_strings() {
        let list = units("USB\\A\0USB\\B\0\0");
        assert_eq!(string_list(&list), vec!["USB\\A", "USB\\B"]);
        assert!(string_list(&units("\0")).is_empty());
        assert!(string_list(&[]).is_empty());
    }

    #[test]
    fn reads_a_string_up_to_its_end() {
        assert_eq!(string_until_nul(&units("WinUSB\0\0\0")), "WinUSB");
        assert_eq!(string_until_nul(&units("no end")), "no end");
    }

    #[test]
    fn errors_name_the_call_and_its_code() {
        let error = PnpError {
            call: "CM_Locate_DevNodeW",
            code: 13,
        };
        assert_eq!(
            error.to_string(),
            "CM_Locate_DevNodeW failed (CONFIGRET 13)"
        );
    }
}
