//! The two streams of sound, with one isochronous transfer per packet.
//! WinUSB fills every packet of a longer transfer to the endpoint's maximum,
//! so this is the only way to send 264 or 270 bytes
//! (`docs/asio-research.md`).

use std::cell::UnsafeCell;
use std::ptr;
use std::sync::Arc;
use std::time::Duration;

use windows_sys::Win32::Devices::Usb::{
    USBD_ISO_PACKET_DESCRIPTOR, WinUsb_ReadIsochPipeAsap, WinUsb_RegisterIsochBuffer,
    WinUsb_UnregisterIsochBuffer, WinUsb_WriteIsochPipeAsap,
};
use windows_sys::core::BOOL;

use super::device::Device;
use super::succeeded;
use super::transfers::{Ended, Transfers};
use crate::error::AudioError;
use crate::format::{FRAME_BYTES, MAX_PACKET, packet_range};

const OUT_INTERFACE: u8 = 0;
const OUT_ENDPOINT: u8 = 0x01;
const IN_INTERFACE: u8 = 1;
const IN_ENDPOINT: u8 = 0x82;

/// Transfers of one packet each, whose memory is registered with WinUSB, as
/// isochronous transfers need.
struct Packets {
    transfers: Transfers,
    /// WinUSB's handle for the registered memory.
    registered: *mut core::ffi::c_void,
}

// SAFETY: the handle is not tied to a thread, and every use needs `&mut self`
// or the only reference.
unsafe impl Send for Packets {}

impl Packets {
    fn new(
        device: &Arc<Device>,
        interface: u8,
        endpoint: u8,
        count: usize,
    ) -> Result<Self, AudioError> {
        let transfers = Transfers::new(device, interface, endpoint, count, MAX_PACKET)?;
        let mut registered = ptr::null_mut();
        // SAFETY: the interface is open as long as `transfers` is. Its memory
        // is `count` times `MAX_PACKET` bytes in one piece, which stay in
        // place until `drop` has unregistered them.
        let done = unsafe {
            WinUsb_RegisterIsochBuffer(
                transfers.interface(),
                transfers.endpoint(),
                transfers.memory(0),
                (count * MAX_PACKET) as u32,
                &mut registered,
            )
        };
        succeeded(done, "WinUsb_RegisterIsochBuffer")?;
        Ok(Self {
            transfers,
            registered,
        })
    }
}

impl Drop for Packets {
    fn drop(&mut self) {
        self.transfers.end_all();
        // SAFETY: the handle came from WinUsb_RegisterIsochBuffer, no transfer
        // uses it any more, and it is unregistered only here.
        unsafe { WinUsb_UnregisterIsochBuffer(self.registered) };
    }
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
    /// Dropped before the descriptors, which Windows writes to until then.
    packets: Packets,
    /// What Windows tells about each slot's packet.
    descriptors: Box<[UnsafeCell<USBD_ISO_PACKET_DESCRIPTOR>]>,
    next: usize,
}

// SAFETY: the descriptors are plain data, and every use needs `&mut self` or
// the only reference.
unsafe impl Send for IsoIn {}

impl IsoIn {
    /// Starts receiving, with `packets` transfers waiting. More of them cost
    /// no latency, because each packet is delivered when it arrives.
    pub fn start(device: &Arc<Device>, packets: usize) -> Result<Self, AudioError> {
        let count = packets.max(2);
        let mut input = Self {
            packets: Packets::new(device, IN_INTERFACE, IN_ENDPOINT, count)?,
            descriptors: (0..count).map(|_| UnsafeCell::default()).collect(),
            next: 0,
        };
        for slot in 0..count {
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
        let transfers = &mut self.packets.transfers;
        if !transfers.ends_within(slot, timeout)? {
            return Ok(None);
        }
        let mut waiting = 0;
        let count = transfers.count();
        for later in 1..count {
            if !transfers.ends_within((slot + later) % count, Duration::ZERO)? {
                break;
            }
            waiting += 1;
        }
        let good = matches!(transfers.finish(slot)?, Ended::Well(_)) && self.take(slot, sound);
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
        self.next = (slot + 1) % count;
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
        let packet = unsafe { self.descriptors[slot].get().read() };
        let Some(range) = packet_range(packet.Offset, packet.Length) else {
            return false;
        };
        if packet.Status != 0 {
            return false;
        }
        let start = self.packets.transfers.memory(slot);
        let start = start.wrapping_add(range.start);
        // SAFETY: `packet_range` keeps the range within this slot's memory,
        // whose transfer is over, so nobody writes to it.
        let bytes = unsafe { std::slice::from_raw_parts(start.cast_const(), range.len()) };
        sound.extend_from_slice(bytes);
        true
    }

    fn submit(&mut self, slot: usize, go_on: bool) -> Result<(), AudioError> {
        let transfers = &mut self.packets.transfers;
        transfers.prepare(slot)?;
        // SAFETY: the slot has no transfer on its way, so its memory, its
        // descriptor and its OVERLAPPED are free. They stay in place until
        // `Packets::drop` has seen the transfer end.
        let submitted = unsafe {
            WinUsb_ReadIsochPipeAsap(
                self.packets.registered,
                (slot * MAX_PACKET) as u32,
                MAX_PACKET as u32,
                BOOL::from(go_on),
                1,
                self.descriptors[slot].get(),
                transfers.overlapped(slot),
            )
        };
        transfers.submitted(slot, submitted, "WinUsb_ReadIsochPipeAsap")
    }
}

/// The sound to the synth. Interface 0 must be on alternate setting 1.
pub struct IsoOut {
    packets: Packets,
    /// The slot of the next packet.
    next: usize,
    /// The packets on their way, the oldest `on_its_way` slots before `next`.
    on_its_way: usize,
    failed: u64,
    last_failure: Option<AudioError>,
}

impl IsoOut {
    /// Makes a stream that can have `packets` packets on their way. Nothing
    /// is sent yet.
    pub fn new(device: &Arc<Device>, packets: usize) -> Result<Self, AudioError> {
        Ok(Self {
            packets: Packets::new(device, OUT_INTERFACE, OUT_ENDPOINT, packets.max(2))?,
            next: 0,
            on_its_way: 0,
            failed: 0,
            last_failure: None,
        })
    }

    /// The packets that have not been sent yet, each one millisecond. Zero
    /// after the first packet means that the synth got nothing for a moment.
    pub fn waiting(&mut self) -> Result<usize, AudioError> {
        while self.on_its_way > 0 && self.oldest_ends_within(Duration::ZERO)? {
            self.finish_oldest()?;
        }
        Ok(self.on_its_way)
    }

    /// Waits until a packet has been sent, or `timeout` has passed.
    pub fn wait(&mut self, timeout: Duration) -> Result<(), AudioError> {
        if self.on_its_way > 0 && self.oldest_ends_within(timeout)? {
            self.finish_oldest()?;
        }
        Ok(())
    }

    /// How many packets ended badly so far.
    pub fn failed(&self) -> u64 {
        self.failed
    }

    /// Why the last of them did.
    pub fn last_failure(&self) -> Option<&AudioError> {
        self.last_failure.as_ref()
    }

    /// Hands over one packet of whole frames. `go_on` puts it right after the
    /// packets on their way; without it, it starts the stream anew. Waits
    /// when every slot is on its way.
    pub fn send(&mut self, packet: &[u8], go_on: bool) -> Result<(), AudioError> {
        let length = packet.len();
        if length == 0 || length > MAX_PACKET || !length.is_multiple_of(FRAME_BYTES) {
            return Err(AudioError::BadPacket(length));
        }
        let count = self.packets.transfers.count();
        if self.on_its_way == count {
            self.finish_oldest()?;
        }
        let slot = self.next;
        let transfers = &mut self.packets.transfers;
        transfers.prepare(slot)?;
        // SAFETY: the slot has no transfer on its way, so nobody else uses its
        // `MAX_PACKET` bytes, and `packet` is no longer than that. The two do
        // not overlap, as the slot's memory is only reachable here.
        unsafe { ptr::copy_nonoverlapping(packet.as_ptr(), transfers.memory(slot), length) };
        // SAFETY: as in `IsoIn::submit`; `length` stays within the slot.
        let submitted = unsafe {
            WinUsb_WriteIsochPipeAsap(
                self.packets.registered,
                (slot * MAX_PACKET) as u32,
                length as u32,
                BOOL::from(go_on),
                transfers.overlapped(slot),
            )
        };
        transfers.submitted(slot, submitted, "WinUsb_WriteIsochPipeAsap")?;
        self.next = (slot + 1) % count;
        self.on_its_way += 1;
        Ok(())
    }

    fn oldest(&self) -> usize {
        let count = self.packets.transfers.count();
        (self.next + count - self.on_its_way) % count
    }

    fn oldest_ends_within(&self, timeout: Duration) -> Result<bool, AudioError> {
        self.packets.transfers.ends_within(self.oldest(), timeout)
    }

    fn finish_oldest(&mut self) -> Result<(), AudioError> {
        let oldest = self.oldest();
        let ended = self.packets.transfers.finish(oldest)?;
        self.on_its_way -= 1;
        if let Ended::Badly(error) = ended {
            self.failed += 1;
            self.last_failure = Some(error);
        }
        Ok(())
    }
}
