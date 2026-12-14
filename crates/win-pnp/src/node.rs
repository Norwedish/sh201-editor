//! What the PnP API reports about a device node, and the parts of reading it
//! that need no Windows call.

use std::fmt;

/// The SH-201's device ID: its hardware ID without the revision.
pub const SH201_DEVICE_ID: &str = r"USB\VID_0582&PID_00AD";

/// The service name of Windows' WinUSB driver.
const WINUSB_SERVICE: &str = "WinUSB";
/// Windows' own INF for WinUSB, and the install section of its generic
/// "WinUsb Device" model.
pub(crate) const WINUSB_INF: &str = "winusb.inf";
const WINUSB_SECTION: &str = "WINUSB";
/// Windows' error code for missing administrator rights.
const ERROR_ACCESS_DENIED: u32 = 5;
/// Windows' error code when the user cancels, such as a UAC prompt.
const ERROR_CANCELLED: u32 = 1223;

/// A device node, as the PnP API reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceNode {
    /// Such as `USB\VID_0582&PID_00AD\8&1B878445&0&2`. The part after the
    /// last backslash depends on the USB port.
    pub instance_id: String,
    /// Whether the device is plugged in. Windows keeps the nodes of devices
    /// that were plugged in before.
    pub present: bool,
    /// Such as `USB\VID_0582&PID_00AD&REV_0100` and `USB\VID_0582&PID_00AD`.
    pub hardware_ids: Vec<String>,
    /// Where it is plugged in, such as `Port_#0002.Hub_#0002`.
    pub location: Option<String>,
    pub driver: Driver,
    /// The INF the driver was installed from, such as `winusb.inf`, or
    /// `oem12.inf` for a driver package that another tool added.
    pub driver_inf: Option<String>,
    /// Windows' problem code, if the node has one. 28 means that no driver
    /// is installed.
    pub problem: Option<u32>,
}

impl DeviceNode {
    /// Whether one of the node's hardware IDs is exactly the SH-201's.
    pub fn has_sh201_hardware_id(&self) -> bool {
        self.hardware_ids
            .iter()
            .any(|id| id.eq_ignore_ascii_case(SH201_DEVICE_ID))
    }

    /// Whether the node runs WinUSB from Windows' own `winusb.inf`, as the
    /// setup installs it. A binding made with Zadig comes from an INF of
    /// Zadig's own, and is not ours to undo.
    pub fn is_our_winusb_binding(&self) -> bool {
        self.driver == Driver::WinUsb
            && self
                .driver_inf
                .as_deref()
                .is_some_and(|inf| inf.eq_ignore_ascii_case(WINUSB_INF))
    }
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

/// Whether `ids` holds `id`. Device instance IDs are not case-sensitive, and
/// Windows' list of all nodes can spell an ID differently from its list of
/// the nodes that are plugged in.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn lists_id(ids: &[String], id: &str) -> bool {
    ids.iter().any(|listed| listed.eq_ignore_ascii_case(id))
}

/// Whether a driver from a driver list is the generic "WinUsb Device" of
/// Windows' own `winusb.inf`, at `expected_inf`. It is recognised by its
/// install section, because the description is translated.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn is_winusb_model(section: &str, inf_file: &str, expected_inf: &str) -> bool {
    section.eq_ignore_ascii_case(WINUSB_SECTION) && inf_file.eq_ignore_ascii_case(expected_inf)
}

/// A Windows call that failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PnpError {
    /// A Configuration Manager call, with the `CONFIGRET` code it returned.
    ConfigManager { call: &'static str, code: u32 },
    /// Another Windows call, such as SetupAPI's, with Windows' error code.
    Windows { call: &'static str, code: u32 },
    /// Windows' `winusb.inf` offered no "WinUsb Device" for the device.
    NoWinUsbDriver,
}

impl PnpError {
    /// Whether the call needed administrator rights.
    pub fn is_access_denied(&self) -> bool {
        matches!(
            self,
            Self::Windows {
                code: ERROR_ACCESS_DENIED,
                ..
            }
        )
    }

    /// Whether the user said no, such as to a UAC prompt.
    pub fn is_cancelled(&self) -> bool {
        matches!(
            self,
            Self::Windows {
                code: ERROR_CANCELLED,
                ..
            }
        )
    }
}

impl fmt::Display for PnpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ConfigManager { call, code } => write!(f, "{call} failed (CONFIGRET {code})"),
            Self::Windows { call, code } => write!(f, "{call} failed (Windows error {code})"),
            Self::NoWinUsbDriver => write!(f, "winusb.inf offered no WinUSB driver for the device"),
        }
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
        let config_manager = PnpError::ConfigManager {
            call: "CM_Locate_DevNodeW",
            code: 13,
        };
        assert_eq!(
            config_manager.to_string(),
            "CM_Locate_DevNodeW failed (CONFIGRET 13)"
        );
        let setup = PnpError::Windows {
            call: "DiInstallDevice",
            code: 5,
        };
        assert_eq!(
            setup.to_string(),
            "DiInstallDevice failed (Windows error 5)"
        );
        assert!(setup.is_access_denied());
        assert!(!config_manager.is_access_denied());
        let declined = PnpError::Windows {
            call: "ShellExecuteExW",
            code: 1223,
        };
        assert!(declined.is_cancelled());
        assert!(!setup.is_cancelled());
    }

    fn node(driver: Driver, driver_inf: Option<&str>) -> DeviceNode {
        DeviceNode {
            instance_id: r"USB\VID_0582&PID_00AD\8&1B878445&0&2".to_string(),
            present: true,
            hardware_ids: vec![
                r"USB\VID_0582&PID_00AD&REV_0100".to_string(),
                r"USB\VID_0582&PID_00AD".to_string(),
            ],
            location: Some("Port_#0002.Hub_#0002".to_string()),
            driver,
            driver_inf: driver_inf.map(str::to_string),
            problem: None,
        }
    }

    #[test]
    fn checks_for_the_exact_hardware_id() {
        assert!(node(Driver::None, None).has_sh201_hardware_id());
        let mut other = node(Driver::None, None);
        other.hardware_ids = vec![r"USB\VID_0582&PID_00AD&MI_02".to_string()];
        assert!(!other.has_sh201_hardware_id());
        other.hardware_ids.clear();
        assert!(!other.has_sh201_hardware_id());
    }

    #[test]
    fn only_a_winusb_binding_through_winusb_inf_is_ours() {
        assert!(node(Driver::WinUsb, Some("winusb.inf")).is_our_winusb_binding());
        assert!(node(Driver::WinUsb, Some("WINUSB.INF")).is_our_winusb_binding());
        // Zadig installs WinUSB through an INF of its own.
        assert!(!node(Driver::WinUsb, Some("oem12.inf")).is_our_winusb_binding());
        assert!(!node(Driver::None, None).is_our_winusb_binding());
    }

    #[test]
    fn finds_an_instance_id_in_any_case() {
        // Windows' two device lists can spell the same ID differently.
        let present = vec![r"USB\VID_0582&PID_00AD\8&1B878445&0&2".to_string()];
        assert!(lists_id(&present, r"USB\VID_0582&PID_00AD\8&1b878445&0&2"));
        assert!(!lists_id(&present, r"USB\VID_0582&PID_00AD\8&1b878445&0&3"));
    }

    #[test]
    fn recognises_the_winusb_model_of_winusb_inf() {
        let inf = r"C:\Windows\INF\winusb.inf";
        assert!(is_winusb_model("WINUSB", inf, inf));
        assert!(is_winusb_model("winusb", r"c:\windows\inf\WINUSB.INF", inf));
        assert!(!is_winusb_model("ADB", inf, inf));
        assert!(!is_winusb_model("WINUSB", r"C:\Users\x\winusb.inf", inf));
    }
}
