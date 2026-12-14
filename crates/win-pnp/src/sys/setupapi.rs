//! SetupAPI calls: choosing Windows' own "WinUsb Device" driver for a device
//! node, installing it there, and uninstalling a device node. These are the
//! steps of Device Manager's "Let me pick" route
//! (`docs/design/winusb-setup.md`).

use std::mem::size_of;
use std::ptr;

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    DI_ENUMSINGLEINF, DI_FLAGSEX_ALLOWEXCLUDEDDRVS, DiInstallDevice, DiUninstallDevice, HDEVINFO,
    SP_DEVINFO_DATA, SP_DEVINSTALL_PARAMS_W, SP_DRVINFO_DATA_V2_W, SP_DRVINFO_DETAIL_DATA_W,
    SPDIT_CLASSDRIVER, SetupDiBuildDriverInfoList, SetupDiCreateDeviceInfoList,
    SetupDiDestroyDeviceInfoList, SetupDiEnumDriverInfoW, SetupDiGetDeviceInstallParamsW,
    SetupDiGetDriverInfoDetailW, SetupDiOpenDeviceInfoW, SetupDiSetDeviceInstallParamsW,
};
use windows_sys::Win32::Foundation::{
    ERROR_INSUFFICIENT_BUFFER, ERROR_NO_MORE_ITEMS, GetLastError,
};
use windows_sys::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
use windows_sys::core::BOOL;

use super::wide;
use crate::node::{PnpError, WINUSB_INF, is_winusb_model, string_until_nul};

/// What `SetupDiCreateDeviceInfoList` returns when it fails.
const INVALID_SET: HDEVINFO = -1;
/// Room for a path, as SetupAPI's fixed path buffers have.
const MAX_PATH: usize = 260;

/// A driver from a driver list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverInfo {
    /// As Windows shows it, such as "WinUsb Device". It may be translated.
    pub description: String,
    /// The full path of its INF.
    pub inf_file: String,
    /// Its install section in the INF.
    pub section: String,
}

/// How an installation or uninstallation ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Done {
    /// Windows needs a restart to finish it.
    pub needs_restart: bool,
}

/// The "WinUsb Device" driver from Windows' own `winusb.inf`, as SetupAPI
/// offers it for the node. This only reads: it builds a driver list.
pub fn winusb_driver(instance_id: &str) -> Result<DriverInfo, PnpError> {
    let mut info = DeviceInfo::open(instance_id)?;
    find_winusb_driver(&mut info).map(|(_, driver)| driver)
}

/// Installs Windows' WinUSB driver on the node. Needs administrator rights,
/// and the device plugged in.
pub fn install_winusb(instance_id: &str) -> Result<Done, PnpError> {
    let mut info = DeviceInfo::open(instance_id)?;
    let (driver, _) = find_winusb_driver(&mut info)?;
    let mut needs_restart: BOOL = 0;
    // SAFETY: `info` holds a valid set with the device, `driver` comes from
    // that device's driver list, and `needs_restart` is a BOOL to write to;
    // all outlive the call. Without a window, null is allowed.
    let installed = unsafe {
        DiInstallDevice(
            ptr::null_mut(),
            info.set,
            &info.device,
            &driver,
            0,
            &mut needs_restart,
        )
    };
    succeeded(installed, "DiInstallDevice")?;
    Ok(Done {
        needs_restart: needs_restart != 0,
    })
}

/// Uninstalls the device node, as Device Manager's "Uninstall device" does.
/// The driver stays in Windows. Needs administrator rights.
pub fn uninstall_device(instance_id: &str) -> Result<Done, PnpError> {
    let info = DeviceInfo::open(instance_id)?;
    let mut needs_restart: BOOL = 0;
    // SAFETY: `info` holds a valid set with the device, and `needs_restart`
    // is a BOOL to write to; both outlive the call. Without a window, null
    // is allowed.
    let uninstalled = unsafe {
        DiUninstallDevice(
            ptr::null_mut(),
            info.set,
            &info.device,
            0,
            &mut needs_restart,
        )
    };
    succeeded(uninstalled, "DiUninstallDevice")?;
    Ok(Done {
        needs_restart: needs_restart != 0,
    })
}

/// A device information set that holds one device node. Dropping it
/// destroys the set, and the driver lists built for it.
struct DeviceInfo {
    set: HDEVINFO,
    device: SP_DEVINFO_DATA,
}

impl DeviceInfo {
    fn open(instance_id: &str) -> Result<Self, PnpError> {
        // SAFETY: without a class and a window, both pointers may be null.
        let set = unsafe { SetupDiCreateDeviceInfoList(ptr::null(), ptr::null_mut()) };
        if set == INVALID_SET {
            return Err(last_error("SetupDiCreateDeviceInfoList"));
        }
        let mut info = Self {
            set,
            device: SP_DEVINFO_DATA {
                cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
                ..Default::default()
            },
        };
        let id = wide(instance_id);
        // SAFETY: `info.set` is the set just created, `id` is a
        // NUL-terminated UTF-16 string, and `info.device` has its cbSize
        // set; all outlive the call. Without a window, null is allowed.
        let opened = unsafe {
            SetupDiOpenDeviceInfoW(info.set, id.as_ptr(), ptr::null_mut(), 0, &mut info.device)
        };
        succeeded(opened, "SetupDiOpenDeviceInfoW")?;
        Ok(info)
    }
}

impl Drop for DeviceInfo {
    fn drop(&mut self) {
        // SAFETY: `set` came from SetupDiCreateDeviceInfoList, and only this
        // drop destroys it.
        let _destroyed = unsafe { SetupDiDestroyDeviceInfoList(self.set) };
    }
}

/// Builds the node's driver list from `winusb.inf` alone, and picks its
/// "WinUsb Device" from it. The node has no setup class while it has no
/// driver, so its class driver list takes the drivers of every class in the
/// INF, the USBDevice class of WinUSB included.
fn find_winusb_driver(
    info: &mut DeviceInfo,
) -> Result<(SP_DRVINFO_DATA_V2_W, DriverInfo), PnpError> {
    let inf = format!(r"{}\INF\{WINUSB_INF}", windows_directory()?);
    let mut params = SP_DEVINSTALL_PARAMS_W {
        cbSize: size_of::<SP_DEVINSTALL_PARAMS_W>() as u32,
        ..Default::default()
    };
    // SAFETY: `info` holds a valid set with the device, and `params` has its
    // cbSize set; both outlive the call.
    let read = unsafe { SetupDiGetDeviceInstallParamsW(info.set, &info.device, &mut params) };
    succeeded(read, "SetupDiGetDeviceInstallParamsW")?;
    // Only this INF, and also drivers that Windows would not offer for this
    // device on its own.
    params.Flags |= DI_ENUMSINGLEINF;
    params.FlagsEx |= DI_FLAGSEX_ALLOWEXCLUDEDDRVS;
    params.DriverPath = path_buffer(&inf)?;
    // SAFETY: as above; `params` is only read.
    let written = unsafe { SetupDiSetDeviceInstallParamsW(info.set, &info.device, &params) };
    succeeded(written, "SetupDiSetDeviceInstallParamsW")?;
    // SAFETY: `info` holds a valid set with the device, which the call may
    // update; both outlive the call.
    let built =
        unsafe { SetupDiBuildDriverInfoList(info.set, &mut info.device, SPDIT_CLASSDRIVER) };
    succeeded(built, "SetupDiBuildDriverInfoList")?;
    for index in 0..u32::MAX {
        let mut driver = SP_DRVINFO_DATA_V2_W {
            cbSize: size_of::<SP_DRVINFO_DATA_V2_W>() as u32,
            ..Default::default()
        };
        // SAFETY: `info` holds the set and the device whose driver list was
        // just built, and `driver` has its cbSize set; all outlive the call.
        let found = unsafe {
            SetupDiEnumDriverInfoW(
                info.set,
                &info.device,
                SPDIT_CLASSDRIVER,
                index,
                &mut driver,
            )
        };
        if found == 0 {
            return Err(match last_error("SetupDiEnumDriverInfoW") {
                PnpError::Setup {
                    code: ERROR_NO_MORE_ITEMS,
                    ..
                } => PnpError::NoWinUsbDriver,
                error => error,
            });
        }
        let detail = driver_detail(info, &driver)?;
        if is_winusb_model(&detail.section, &detail.inf_file, &inf) {
            return Ok((driver, detail));
        }
    }
    Err(PnpError::NoWinUsbDriver)
}

/// The description, INF and install section of a driver from the list.
fn driver_detail(info: &DeviceInfo, driver: &SP_DRVINFO_DATA_V2_W) -> Result<DriverInfo, PnpError> {
    let size = size_of::<SP_DRVINFO_DETAIL_DATA_W>() as u32;
    let mut detail = SP_DRVINFO_DETAIL_DATA_W {
        cbSize: size,
        ..Default::default()
    };
    let mut required = 0;
    // SAFETY: `detail` is a whole SP_DRVINFO_DETAIL_DATA_W with its cbSize
    // set, of the size passed; `info` and `driver` are valid, and `required`
    // is a u32 to write to; all outlive the call.
    let read = unsafe {
        SetupDiGetDriverInfoDetailW(
            info.set,
            &info.device,
            driver,
            &mut detail,
            size,
            &mut required,
        )
    };
    // Without room for all hardware IDs the call still fills in the fixed
    // fields, which are all that is read here.
    if let Err(error) = succeeded(read, "SetupDiGetDriverInfoDetailW")
        && !matches!(
            error,
            PnpError::Setup {
                code: ERROR_INSUFFICIENT_BUFFER,
                ..
            }
        )
    {
        return Err(error);
    }
    // Copied out first: on 32-bit x86 the struct is packed.
    let (description, inf_file, section) = (
        detail.DrvDescription,
        detail.InfFileName,
        detail.SectionName,
    );
    Ok(DriverInfo {
        description: string_until_nul(&description),
        inf_file: string_until_nul(&inf_file),
        section: string_until_nul(&section),
    })
}

/// Windows' own folder, such as `C:\Windows`, from Windows itself rather
/// than from an environment variable that the caller could set.
fn windows_directory() -> Result<String, PnpError> {
    let mut buffer = [0_u16; MAX_PATH];
    // SAFETY: `buffer` has room for the number of UTF-16 units passed, and
    // outlives the call.
    let length = unsafe { GetSystemWindowsDirectoryW(buffer.as_mut_ptr(), MAX_PATH as u32) };
    match buffer.get(..length as usize) {
        Some(path) if !path.is_empty() && path.len() < MAX_PATH => {
            Ok(String::from_utf16_lossy(path))
        }
        _ => Err(last_error("GetSystemWindowsDirectoryW")),
    }
}

/// `path` as a NUL-terminated fixed buffer, like SP_DEVINSTALL_PARAMS_W's
/// DriverPath.
fn path_buffer(path: &str) -> Result<[u16; MAX_PATH], PnpError> {
    let units = wide(path);
    let mut buffer = [0_u16; MAX_PATH];
    buffer
        .get_mut(..units.len())
        .ok_or(PnpError::Setup {
            call: "SetupDiSetDeviceInstallParamsW",
            code: ERROR_INSUFFICIENT_BUFFER,
        })?
        .copy_from_slice(&units);
    Ok(buffer)
}

fn succeeded(result: BOOL, call: &'static str) -> Result<(), PnpError> {
    if result != 0 {
        Ok(())
    } else {
        Err(last_error(call))
    }
}

/// The error of the SetupAPI call just made on this thread.
fn last_error(call: &'static str) -> PnpError {
    // SAFETY: GetLastError only reads this thread's last error code.
    let code = unsafe { GetLastError() };
    PnpError::Setup { call, code }
}
