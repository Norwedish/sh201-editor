//! The two streams of sound, with one isochronous transfer per packet.
//! WinUSB fills every packet of a longer transfer to the endpoint's maximum,
//! so this is the only way to send 264 or 270 bytes
//! (`docs/asio-research.md`).

use std::cell::UnsafeCell;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr;
use std::sync::Arc;
use std::time::Duration;

use windows_sys::Win32::Devices::Usb::{
    USBD_ISO_PACKET_DESCRIPTOR, WinUsb_AbortPipe, WinUsb_GetOverlappedResult,
    WinUsb_ReadIsochPipeAsap, WinUsb_RegisterIsochBuffer, WinUsb_UnregisterIsochBuffer,
    WinUsb_WriteIsochPipeAsap,
};
use windows_sys::Win32::Foundation::{ERROR_IO_PENDING, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::System::IO::OVERLAPPED;
use windows_sys::Win32::System::Threading::{CreateEventW, ResetEvent, WaitForSingleObject};
use windows_sys::core::BOOL;

use super::device::Device;
use super::{last_error, succeeded};
use crate::error::AudioError;
use crate::format::{FRAME_BYTES, MAX_PACKET, packet_range};

const OUT_INTERFACE: u8 = 0;
const OUT_ENDPOINT: u8 = 0x01;
const IN_INTERFACE: u8 = 1;
const IN_ENDPOINT: u8 = 0x82;

/// How a transfer ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ended {
    Well,
    /// The transfer failed, but the device is still there.
    Badly,
}

/// The memory of a stream's transfers, one per slot. Windows writes to it
/// while a transfer is on its way, so Rust reaches it only through raw
/// pointers, and only for a slot that is not on its way.
struct Slots {
    device: Arc<Device>,
    interface: u8,
    endpoint: u8,
    /// `MAX_PACKET` bytes per slot, registered with WinUSB.
    buffer: Box<[UnsafeCell<u8>]>,
    descriptors: Box<[UnsafeCell<USBD_ISO_PACKET_DESCRIPTOR>]>,
    overlapped: Box<[UnsafeCell<OVERLAPPED>]>,
    /// The event of each slot's OVERLAPPED.
    events: Vec<OwnedHandle>,
    on_its_way: Vec<bool>,
    /// WinUSB's handle for the registered buffer.
    registered: *mut core::ffi::c_void,
}

// SAFETY: nothing in it is tied to a thread, and every use needs `&mut self`
// or the only reference, so two threads never touch a slot at once.
unsafe impl Send for Slots {}

impl Slots {
    fn new(
        device: &Arc<Device>,
        interface: u8,
        endpoint: u8,
        count: usize,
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
        let buffer: Box<[UnsafeCell<u8>]> = (0..count * MAX_PACKET)
            .map(|_| UnsafeCell::new(0))
            .collect();
        let bytes = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
        let mut registered = ptr::null_mut();
        // SAFETY: the interface is open as long as `device` is, which this
        // keeps. The buffer has `bytes` bytes on the heap, which stay in
        // place until `drop` has unregistered them.
        let done = unsafe {
            WinUsb_RegisterIsochBuffer(
                device.interface(interface),
                endpoint,
                first_byte(&buffer),
                bytes,
                &mut registered,
            )
        };
        succeeded(done, "WinUsb_RegisterIsochBuffer")?;
        Ok(Self {
            device: Arc::clone(device),
            interface,
            endpoint,
            buffer,
            descriptors: (0..count).map(|_| UnsafeCell::default()).collect(),
            overlapped,
            events,
            on_its_way: vec![false; count],
            registered,
        })
    }

    fn count(&self) -> usize {
        self.events.len()
    }

    /// Makes the slot's event wait for the next transfer instead of telling
    /// of the last one.
    fn prepare(&self, slot: usize) -> Result<(), AudioError> {
        // SAFETY: the event is open as long as `self` is.
        let reset = unsafe { ResetEvent(self.events[slot].as_raw_handle()) };
        succeeded(reset, "ResetEvent")
    }

    /// Whether the slot's transfer ends within `timeout`.
    fn ends_within(&self, slot: usize, timeout: Duration) -> Result<bool, AudioError> {
        let milliseconds = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX - 1);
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
    fn finish(&mut self, slot: usize) -> Result<Ended, AudioError> {
        let mut bytes = 0;
        // SAFETY: the interface is open as long as `self` is, and this slot's
        // OVERLAPPED was given to WinUSB for a transfer. Waiting (TRUE) makes
        // sure that Windows is done with the slot when this returns.
        let done = unsafe {
            WinUsb_GetOverlappedResult(
                self.device.interface(self.interface),
                self.overlapped[slot].get(),
                &mut bytes,
                1,
            )
        };
        let ended = succeeded(done, "WinUsb_GetOverlappedResult");
        self.on_its_way[slot] = false;
        match ended {
            Ok(()) => Ok(Ended::Well),
            Err(AudioError::Disconnected) => Err(AudioError::Disconnected),
            Err(_) => Ok(Ended::Badly),
        }
    }

    /// Notes that a transfer was handed to Windows, if it was. `submitted` is
    /// what the call returned.
    fn submitted(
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
}

impl Drop for Slots {
    fn drop(&mut self) {
        // SAFETY: the interface is open as long as `self` is.
        unsafe { WinUsb_AbortPipe(self.device.interface(self.interface), self.endpoint) };
        // The memory may be freed only when Windows is done with every slot.
        for slot in 0..self.count() {
            if self.on_its_way[slot] {
                // An aborted transfer ends badly, which is what we want here.
                let _ = self.finish(slot);
            }
        }
        // SAFETY: the handle came from WinUsb_RegisterIsochBuffer, no transfer
        // uses it any more, and it is unregistered only here.
        unsafe { WinUsb_UnregisterIsochBuffer(self.registered) };
    }
}

/// The start of the buffer. The cells allow writing through it.
fn first_byte(buffer: &[UnsafeCell<u8>]) -> *mut u8 {
    buffer.as_ptr().cast::<u8>().cast_mut()
}

/// An event that stays set until a new transfer resets it.
fn new_event() -> Result<OwnedHandle, AudioError> {
    // SAFETY: both pointers may be null: default security and no name.
    let event = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
    succeeded(BOOL::from(!event.is_null()), "CreateEventW")?;
    // SAFETY: CreateEventW just returned this handle, and nobody else has it.
    Ok(unsafe { OwnedHandle::from_raw_handle(event) })
}

/// What came with one packet from the synth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Received {
    /// Whether the packet arrived well. If not, nothing was added.
    pub good: bool,
    /// How many later packets were already waiting: how many milliseconds
    /// late this one is read.
    pub waiting: usize,
    /// Whether the stream had run dry and was started again, so packets were
    /// lost.
    pub restarted: bool,
}

/// The sound from the synth. Interface 1 must be on alternate setting 1.
pub struct IsoIn {
    slots: Slots,
    next: usize,
}

impl IsoIn {
    /// Starts receiving, with `packets` transfers waiting. More of them cost
    /// no latency, because each packet is delivered when it arrives.
    pub fn start(device: &Arc<Device>, packets: usize) -> Result<Self, AudioError> {
        let slots = Slots::new(device, IN_INTERFACE, IN_ENDPOINT, packets.max(2))?;
        let mut input = Self { slots, next: 0 };
        for slot in 0..input.slots.count() {
            input.submit(slot, slot > 0)?;
        }
        Ok(input)
    }

    /// Waits for the next packet and adds its bytes to `sound`. `None` when
    /// nothing arrives within `timeout`.
    pub fn receive(
        &mut self,
        sound: &mut Vec<u8>,
        timeout: Duration,
    ) -> Result<Option<Received>, AudioError> {
        let slot = self.next;
        if !self.slots.ends_within(slot, timeout)? {
            return Ok(None);
        }
        let mut waiting = 0;
        for later in 1..self.slots.count() {
            let later = (slot + later) % self.slots.count();
            if !self.slots.ends_within(later, Duration::ZERO)? {
                break;
            }
            waiting += 1;
        }
        let good = self.slots.finish(slot)? == Ended::Well && self.take(slot, sound);
        // When every transfer has ended, the stream has run dry, and WinUSB
        // refuses to continue it.
        let restarted = match self.submit(slot, true) {
            Ok(()) => false,
            Err(AudioError::Disconnected) => return Err(AudioError::Disconnected),
            Err(_) => {
                self.submit(slot, false)?;
                true
            }
        };
        self.next = (slot + 1) % self.slots.count();
        Ok(Some(Received {
            good,
            waiting,
            restarted,
        }))
    }

    /// Adds the packet of a finished slot to `sound`, if it is a good one.
    fn take(&self, slot: usize, sound: &mut Vec<u8>) -> bool {
        // SAFETY: the slot's transfer is over, so Windows no longer writes to
        // the descriptor, and `&self` keeps a new transfer from starting.
        let packet = unsafe { self.slots.descriptors[slot].get().read() };
        let Some(range) = packet_range(slot * MAX_PACKET, packet.Offset, packet.Length) else {
            return false;
        };
        if packet.Status != 0 {
            return false;
        }
        let start = first_byte(&self.slots.buffer).wrapping_add(range.start);
        // SAFETY: `packet_range` keeps the range within this slot's part of
        // the buffer, whose transfer is over, so nobody writes to it.
        let bytes = unsafe { std::slice::from_raw_parts(start.cast_const(), range.len()) };
        sound.extend_from_slice(bytes);
        true
    }

    fn submit(&mut self, slot: usize, go_on: bool) -> Result<(), AudioError> {
        self.slots.prepare(slot)?;
        let offset = (slot * MAX_PACKET) as u32;
        // SAFETY: the slot has no transfer on its way, so its part of the
        // buffer, its descriptor and its OVERLAPPED are free. They stay in
        // place until `Slots::drop` has seen the transfer end.
        let submitted = unsafe {
            WinUsb_ReadIsochPipeAsap(
                self.slots.registered,
                offset,
                MAX_PACKET as u32,
                BOOL::from(go_on),
                1,
                self.slots.descriptors[slot].get(),
                self.slots.overlapped[slot].get(),
            )
        };
        self.slots
            .submitted(slot, submitted, "WinUsb_ReadIsochPipeAsap")
    }
}

/// The sound to the synth. Interface 0 must be on alternate setting 1.
pub struct IsoOut {
    slots: Slots,
    /// The slot of the next packet.
    next: usize,
    /// The packets on their way, the oldest `on_its_way` slots before `next`.
    on_its_way: usize,
    failed: u64,
}

impl IsoOut {
    /// Makes a stream that can have `packets` packets on their way. Nothing
    /// is sent yet.
    pub fn new(device: &Arc<Device>, packets: usize) -> Result<Self, AudioError> {
        Ok(Self {
            slots: Slots::new(device, OUT_INTERFACE, OUT_ENDPOINT, packets.max(2))?,
            next: 0,
            on_its_way: 0,
            failed: 0,
        })
    }

    /// The packets that have not been sent yet, each one millisecond. Zero
    /// after the first packet means that the synth got nothing for a moment.
    pub fn waiting(&mut self) -> Result<usize, AudioError> {
        while self.on_its_way > 0 && self.slots.ends_within(self.oldest(), Duration::ZERO)? {
            self.finish_oldest()?;
        }
        Ok(self.on_its_way)
    }

    /// Waits until a packet has been sent, or `timeout` has passed.
    pub fn wait(&mut self, timeout: Duration) -> Result<(), AudioError> {
        if self.on_its_way > 0 && self.slots.ends_within(self.oldest(), timeout)? {
            self.finish_oldest()?;
        }
        Ok(())
    }

    /// How many packets ended badly so far.
    pub fn failed(&self) -> u64 {
        self.failed
    }

    /// Hands over one packet of whole frames. `go_on` puts it right after the
    /// packets on their way; without it, it starts the stream anew. Waits
    /// when every slot is on its way.
    pub fn send(&mut self, packet: &[u8], go_on: bool) -> Result<(), AudioError> {
        let length = packet.len();
        if length == 0 || length > MAX_PACKET || !length.is_multiple_of(FRAME_BYTES) {
            return Err(AudioError::BadPacket(length));
        }
        if self.on_its_way == self.slots.count() {
            self.finish_oldest()?;
        }
        let slot = self.next;
        self.slots.prepare(slot)?;
        let offset = slot * MAX_PACKET;
        let start = first_byte(&self.slots.buffer).wrapping_add(offset);
        // SAFETY: the slot has no transfer on its way, so nobody else uses its
        // `MAX_PACKET` bytes, and `packet` is no longer than that. The two do
        // not overlap, as the buffer is only reachable here.
        unsafe { ptr::copy_nonoverlapping(packet.as_ptr(), start, length) };
        // SAFETY: as in `IsoIn::submit`; `length` stays within the slot.
        let submitted = unsafe {
            WinUsb_WriteIsochPipeAsap(
                self.slots.registered,
                offset as u32,
                length as u32,
                BOOL::from(go_on),
                self.slots.overlapped[slot].get(),
            )
        };
        self.slots
            .submitted(slot, submitted, "WinUsb_WriteIsochPipeAsap")?;
        self.next = (slot + 1) % self.slots.count();
        self.on_its_way += 1;
        Ok(())
    }

    fn oldest(&self) -> usize {
        (self.next + self.slots.count() - self.on_its_way) % self.slots.count()
    }

    fn finish_oldest(&mut self) -> Result<(), AudioError> {
        let ended = self.slots.finish(self.oldest())?;
        self.on_its_way -= 1;
        if ended == Ended::Badly {
            self.failed += 1;
        }
        Ok(())
    }
}
