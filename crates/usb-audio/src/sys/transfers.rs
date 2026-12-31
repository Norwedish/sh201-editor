//! Transfers that Windows works on while the program goes on: the memory and
//! the events of one endpoint's transfers. The sound's streams and the MIDI
//! reads are both built on it.

use std::cell::UnsafeCell;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr;
use std::sync::Arc;
use std::time::Duration;

use windows_sys::Win32::Devices::Usb::{
    WINUSB_INTERFACE_HANDLE, WinUsb_AbortPipe, WinUsb_GetOverlappedResult,
};
use windows_sys::Win32::Foundation::{ERROR_IO_PENDING, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::System::IO::OVERLAPPED;
use windows_sys::Win32::System::Threading::{CreateEventW, ResetEvent, WaitForSingleObject};
use windows_sys::core::BOOL;

use super::device::Device;
use super::{last_error, succeeded};
use crate::error::AudioError;

/// How a transfer ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    /// Well, with this many bytes.
    Well(usize),
    /// The transfer failed, but the device is still there.
    Badly(AudioError),
}

/// The transfers of one endpoint, one per slot. Windows writes to their
/// memory while they are on their way, so Rust reaches it only through raw
/// pointers, and only for a slot that is not on its way.
pub struct Transfers {
    device: Arc<Device>,
    interface: u8,
    endpoint: u8,
    /// The bytes of each slot.
    size: usize,
    buffer: Box<[UnsafeCell<u8>]>,
    overlapped: Box<[UnsafeCell<OVERLAPPED>]>,
    /// The event of each slot's OVERLAPPED.
    events: Vec<OwnedHandle>,
    on_its_way: Vec<bool>,
}

// SAFETY: nothing in it is tied to a thread, and every use needs `&mut self`
// or the only reference, so two threads never touch a slot at once.
unsafe impl Send for Transfers {}

impl Transfers {
    pub fn new(
        device: &Arc<Device>,
        interface: u8,
        endpoint: u8,
        count: usize,
        size: usize,
    ) -> Result<Self, AudioError> {
        let events = (0..count)
            .map(|_| new_event())
            .collect::<Result<Vec<_>, _>>()?;
        let overlapped = events
            .iter()
            .map(|event| {
                UnsafeCell::new(OVERLAPPED {
                    hEvent: event.as_raw_handle(),
                    ..OVERLAPPED::default()
                })
            })
            .collect();
        Ok(Self {
            device: Arc::clone(device),
            interface,
            endpoint,
            size,
            buffer: (0..count * size).map(|_| UnsafeCell::new(0)).collect(),
            overlapped,
            events,
            on_its_way: vec![false; count],
        })
    }

    pub fn count(&self) -> usize {
        self.events.len()
    }

    /// WinUSB's handle for the interface, open as long as this is.
    pub fn interface(&self) -> WINUSB_INTERFACE_HANDLE {
        self.device.interface(self.interface)
    }

    pub fn endpoint(&self) -> u8 {
        self.endpoint
    }

    /// Where a slot's memory starts. It holds `size` bytes, which stay in
    /// place as long as this lives. The cells allow writing through it.
    pub fn memory(&self, slot: usize) -> *mut u8 {
        let first = self.buffer.as_ptr().cast::<u8>().cast_mut();
        first.wrapping_add(slot * self.size)
    }

    /// The slot's OVERLAPPED, which stays in place as long as this lives.
    pub fn overlapped(&self, slot: usize) -> *mut OVERLAPPED {
        self.overlapped[slot].get()
    }

    /// Makes the slot's event wait for the next transfer instead of telling
    /// of the last one.
    pub fn prepare(&self, slot: usize) -> Result<(), AudioError> {
        // SAFETY: the event is open as long as `self` is.
        let reset = unsafe { ResetEvent(self.events[slot].as_raw_handle()) };
        succeeded(reset, "ResetEvent")
    }

    /// Notes that a transfer was handed to Windows, if it was. `submitted` is
    /// what the call returned.
    pub fn submitted(
        &mut self,
        slot: usize,
        submitted: BOOL,
        call: &'static str,
    ) -> Result<(), AudioError> {
        if submitted == 0 {
            let code = last_error();
            if code != ERROR_IO_PENDING {
                return Err(AudioError::from_code(call, code));
            }
        }
        self.on_its_way[slot] = true;
        Ok(())
    }

    pub fn is_on_its_way(&self, slot: usize) -> bool {
        self.on_its_way[slot]
    }

    /// Whether the slot's transfer ends within `timeout`.
    pub fn ends_within(&self, slot: usize, timeout: Duration) -> Result<bool, AudioError> {
        // Rounded up, so a short wait does not become none. The largest
        // number would mean waiting for ever.
        let milliseconds = timeout.as_micros().div_ceil(1000);
        let milliseconds =
            u32::try_from(milliseconds).map_or(u32::MAX - 1, |ms| ms.min(u32::MAX - 1));
        // SAFETY: the event is open as long as `self` is.
        let waited =
            unsafe { WaitForSingleObject(self.events[slot].as_raw_handle(), milliseconds) };
        match waited {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT => Ok(false),
            _ => Err(AudioError::from_code("WaitForSingleObject", last_error())),
        }
    }

    /// Waits until the slot's transfer is over. Its memory is ours again
    /// afterwards.
    pub fn finish(&mut self, slot: usize) -> Result<Ended, AudioError> {
        let mut bytes = 0;
        // SAFETY: the interface is open as long as `self` is, and this slot's
        // OVERLAPPED was given to WinUSB for a transfer. Waiting (TRUE) makes
        // sure that Windows is done with the slot when this returns.
        let done = unsafe {
            WinUsb_GetOverlappedResult(self.interface(), self.overlapped(slot), &mut bytes, 1)
        };
        let ended = succeeded(done, "WinUsb_GetOverlappedResult");
        self.on_its_way[slot] = false;
        match ended {
            Ok(()) => Ok(Ended::Well(bytes as usize)),
            Err(AudioError::Disconnected) => Err(AudioError::Disconnected),
            Err(error) => Ok(Ended::Badly(error)),
        }
    }

    /// Ends every transfer, and waits until Windows is done with them.
    pub fn end_all(&mut self) {
        if !self.on_its_way.contains(&true) {
            return;
        }
        // SAFETY: the interface is open as long as `self` is.
        unsafe { WinUsb_AbortPipe(self.interface(), self.endpoint) };
        for slot in 0..self.count() {
            if self.on_its_way[slot] {
                // An aborted transfer ends badly, which is what we want here.
                let _ = self.finish(slot);
            }
        }
    }
}

impl Drop for Transfers {
    /// The memory may be freed only when Windows is done with every slot.
    fn drop(&mut self) {
        self.end_all();
    }
}

/// An event that stays set until a new transfer resets it.
fn new_event() -> Result<OwnedHandle, AudioError> {
    // SAFETY: both pointers may be null: default security and no name.
    let event = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
    succeeded(BOOL::from(!event.is_null()), "CreateEventW")?;
    // SAFETY: CreateEventW just returned this handle, and nobody else has it.
    Ok(unsafe { OwnedHandle::from_raw_handle(event) })
}
