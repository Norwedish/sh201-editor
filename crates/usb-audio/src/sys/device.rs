//! The open SH-201: its three interfaces, their alternate settings, and the
//! MIDI endpoints.

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr;
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW,
    CM_Get_Device_Interface_ListW, CONFIGRET, CR_BUFFER_SMALL, CR_SUCCESS,
};
use windows_sys::Win32::Devices::Usb::{
    GUID_DEVINTERFACE_USB_DEVICE, PIPE_TRANSFER_TIMEOUT, WINUSB_INTERFACE_HANDLE,
    WINUSB_PIPE_INFORMATION_EX, WinUsb_Free, WinUsb_GetAssociatedInterface, WinUsb_Initialize,
    WinUsb_QueryPipeEx, WinUsb_SetCurrentAlternateSetting, WinUsb_SetPipePolicy, WinUsb_WritePipe,
};
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_BUSY, ERROR_NO_MORE_ITEMS, GENERIC_READ, GENERIC_WRITE,
    INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};

use super::{last_error, succeeded};
use crate::error::AudioError;

/// How the SH-201's USB IDs appear in the path of its device interface.
const SH201_IN_PATH: &str = "vid_0582&pid_00ad";
/// Tries at reading the list of paths, which can grow between asking for its
/// size and reading it.
const LIST_ATTEMPTS: usize = 3;
const INTERFACES: usize = 3;
pub(super) const MIDI_INTERFACE: u8 = 2;
const MIDI_OUT: u8 = 0x03;
pub(super) const MIDI_IN: u8 = 0x84;
/// How long a MIDI write may take, in milliseconds.
const WRITE_TIMEOUT: u32 = 1000;
/// How often a busy WinUSB is asked again for an alternate setting, a
/// millisecond apart. It is busy now and then while another thread uses the
/// MIDI endpoints; in the audio trial the second try worked, after 4 ms.
const BUSY_TRIES: u32 = 500;
/// How long Windows may take to notice that the SH-201 was unplugged, after
/// the first call that failed because of it.
const NOTICED_WITHIN: Duration = Duration::from_secs(1);
const NOTICE_POLL: Duration = Duration::from_millis(20);

/// What WinUSB tells about one endpoint of an alternate setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PipeInfo {
    /// The endpoint's address, such as `0x82`.
    pub endpoint: u8,
    /// The transfer type: 0 control, 1 isochronous, 2 bulk, 3 interrupt.
    pub kind: i32,
    pub max_packet: u16,
    pub interval: u8,
    pub max_bytes_per_interval: u32,
}

/// The SH-201, opened through WinUSB. Only one program can have it open.
pub struct Device {
    /// WinUSB's handle for each interface, by its number.
    interfaces: [WINUSB_INTERFACE_HANDLE; INTERFACES],
    /// The path it was opened with, which exists while it is plugged in.
    path: String,
    /// Closed after the interfaces, as fields are dropped after `drop`.
    _file: OwnedHandle,
}

// SAFETY: WinUSB's handles are not tied to a thread, and its functions may be
// called from several threads at once; Windows orders them in the driver.
unsafe impl Send for Device {}
// SAFETY: as above. The handles themselves do not change until `drop`, which
// has the only reference.
unsafe impl Sync for Device {}

impl Device {
    /// Opens the first SH-201 that has the WinUSB driver. Every interface is
    /// then on alternate setting 0, on which the two for sound are silent.
    pub fn open() -> Result<Self, AudioError> {
        let path = device_paths()?
            .into_iter()
            .find(|path| path.to_ascii_lowercase().contains(SH201_IN_PATH))
            .ok_or(AudioError::NotFound)?;
        let file = open_file(&path)?;
        let mut first = ptr::null_mut();
        // SAFETY: `file` is an open device, opened with FILE_FLAG_OVERLAPPED
        // as WinUSB asks, and `first` is a handle to write to.
        let opened = unsafe { WinUsb_Initialize(file.as_raw_handle(), &mut first) };
        succeeded(opened, "WinUsb_Initialize")?;
        // From here on, dropping the device frees the interfaces it has.
        let mut device = Self {
            interfaces: [first, ptr::null_mut(), ptr::null_mut()],
            path,
            _file: file,
        };
        for (index, interface) in (0u8..).zip(&mut device.interfaces[1..]) {
            // SAFETY: `first` is the open handle of the first interface, and
            // `interface` is a handle to write to.
            let opened = unsafe { WinUsb_GetAssociatedInterface(first, index, interface) };
            succeeded(opened, "WinUsb_GetAssociatedInterface")?;
        }
        // SAFETY: the handle is open as long as `device` is, and the value is
        // a u32, as this policy asks, which outlives the call.
        let set = unsafe {
            WinUsb_SetPipePolicy(
                device.interface(MIDI_INTERFACE),
                MIDI_OUT,
                PIPE_TRANSFER_TIMEOUT,
                size_of::<u32>() as u32,
                ptr::from_ref(&WRITE_TIMEOUT).cast(),
            )
        };
        succeeded(set, "WinUsb_SetPipePolicy")?;
        Ok(device)
    }

    /// The first transfers that fail after unplugging end with error 31, which
    /// a device that is still there can give too. So this looks whether it is,
    /// and gives `Disconnected` if not.
    pub(super) fn explain(&self, error: AudioError) -> AudioError {
        if !matches!(error, AudioError::Windows { .. }) {
            return error;
        }
        let deadline = Instant::now() + NOTICED_WITHIN;
        loop {
            match device_paths() {
                Ok(paths) if !paths.contains(&self.path) => return AudioError::Disconnected,
                _ if Instant::now() >= deadline => return error,
                _ => thread::sleep(NOTICE_POLL),
            }
        }
    }

    pub(super) fn interface(&self, number: u8) -> WINUSB_INTERFACE_HANDLE {
        self.interfaces[usize::from(number)]
    }

    /// Selects an alternate setting. Setting 1 starts the sound of
    /// interfaces 0 and 1, and 0 stops it.
    pub fn set_alternate(&self, interface: u8, setting: u8) -> Result<(), AudioError> {
        let mut tries = 0;
        loop {
            tries += 1;
            // SAFETY: the handle is open as long as `self` is.
            let set =
                unsafe { WinUsb_SetCurrentAlternateSetting(self.interface(interface), setting) };
            match succeeded(set, "WinUsb_SetCurrentAlternateSetting") {
                Err(AudioError::Windows {
                    code: ERROR_BUSY, ..
                }) if tries < BUSY_TRIES => thread::sleep(Duration::from_millis(1)),
                result => return result,
            }
        }
    }

    /// The endpoints of an alternate setting, without selecting it.
    pub fn pipes(&self, interface: u8, setting: u8) -> Result<Vec<PipeInfo>, AudioError> {
        let mut pipes = Vec::new();
        for index in 0..=u8::MAX {
            let mut info = WINUSB_PIPE_INFORMATION_EX::default();
            // SAFETY: the handle is open as long as `self` is, and `info` is
            // the structure to write to.
            let found =
                unsafe { WinUsb_QueryPipeEx(self.interface(interface), setting, index, &mut info) };
            if found == 0 {
                return match last_error() {
                    ERROR_NO_MORE_ITEMS => Ok(pipes),
                    code => Err(AudioError::from_code("WinUsb_QueryPipeEx", code)),
                };
            }
            pipes.push(PipeInfo {
                endpoint: info.PipeId,
                kind: info.PipeType,
                max_packet: info.MaximumPacketSize,
                interval: info.Interval,
                max_bytes_per_interval: info.MaximumBytesPerInterval,
            });
        }
        Ok(pipes)
    }

    /// Writes one transfer of USB-MIDI packets.
    pub fn write_midi(&self, data: &[u8]) -> Result<(), AudioError> {
        let mut written = 0;
        // SAFETY: the handle is open as long as `self` is. Without an
        // OVERLAPPED the call returns only when the transfer is over, so
        // `data` and `written` outlive it.
        let done = unsafe {
            WinUsb_WritePipe(
                self.interface(MIDI_INTERFACE),
                MIDI_OUT,
                data.as_ptr(),
                length(data),
                &mut written,
                ptr::null(),
            )
        };
        succeeded(done, "WinUsb_WritePipe").map_err(|error| self.explain(error))
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // The first interface goes last, as the others came from it.
        for interface in self.interfaces.into_iter().rev() {
            if !interface.is_null() {
                // SAFETY: the handle came from WinUSB, is freed only here, and
                // no stream uses it any more, as a stream keeps the device.
                unsafe { WinUsb_Free(interface) };
            }
        }
    }
}

fn length(buffer: &[u8]) -> u32 {
    u32::try_from(buffer.len()).unwrap_or(u32::MAX)
}

fn open_file(path: &str) -> Result<OwnedHandle, AudioError> {
    let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
    // SAFETY: `wide` is a NUL-terminated UTF-16 string that outlives the
    // call; the security attributes and the template may be null.
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED,
            ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(match last_error() {
            // Seen in hardware session 2 when another program has it open.
            ERROR_ACCESS_DENIED => AudioError::Busy,
            code => AudioError::from_code("CreateFileW", code),
        });
    }
    // SAFETY: CreateFileW just returned this handle, and nobody else has it.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

/// The paths of every USB device that is plugged in and has a driver.
fn device_paths() -> Result<Vec<String>, AudioError> {
    for _ in 0..LIST_ATTEMPTS {
        let mut length = 0;
        // SAFETY: `length` is a u32 to write to and the GUID is a constant;
        // both outlive the call. A null device ID means every device.
        let code = unsafe {
            CM_Get_Device_Interface_List_SizeW(
                &mut length,
                &GUID_DEVINTERFACE_USB_DEVICE,
                ptr::null(),
                CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
            )
        };
        check("CM_Get_Device_Interface_List_SizeW", code)?;
        let mut list = vec![0u16; length as usize];
        // SAFETY: `list` has room for `length` UTF-16 units, and it and the
        // GUID outlive the call.
        let code = unsafe {
            CM_Get_Device_Interface_ListW(
                &GUID_DEVINTERFACE_USB_DEVICE,
                ptr::null(),
                list.as_mut_ptr(),
                length,
                CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
            )
        };
        if code == CR_BUFFER_SMALL {
            continue;
        }
        check("CM_Get_Device_Interface_ListW", code)?;
        return Ok(list
            .split(|unit| *unit == 0)
            .filter(|path| !path.is_empty())
            .map(String::from_utf16_lossy)
            .collect());
    }
    Err(AudioError::Windows {
        call: "CM_Get_Device_Interface_ListW",
        code: CR_BUFFER_SMALL,
    })
}

/// The Configuration Manager has error codes of its own, so none of them is
/// read as a vanished device.
fn check(call: &'static str, code: CONFIGRET) -> Result<(), AudioError> {
    if code == CR_SUCCESS {
        Ok(())
    } else {
        Err(AudioError::Windows { call, code })
    }
}
