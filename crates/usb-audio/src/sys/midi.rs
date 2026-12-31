//! Reading the SH-201's MIDI endpoint.

use std::ptr;
use std::sync::Arc;
use std::time::Duration;

use windows_sys::Win32::Devices::Usb::WinUsb_ReadPipe;

use super::device::{Device, MIDI_IN, MIDI_INTERFACE};
use super::transfers::{Ended, Transfers};
use crate::error::AudioError;

/// The packet size of the MIDI endpoints (hardware session 1).
const PACKET: usize = 32;
/// Reads kept waiting, so Windows keeps asking the SH-201 for data between
/// two calls and its 64-event buffer does not fill up. With one read, a busy
/// PC lost packets (the audio trial).
const READS: usize = 8;

/// The USB-MIDI packets from the synth. Only one of these should read at a
/// time, as two would each get a part of the packets.
pub struct MidiIn {
    device: Arc<Device>,
    transfers: Transfers,
    next: usize,
}

impl MidiIn {
    pub fn start(device: &Arc<Device>) -> Result<Self, AudioError> {
        let transfers = Transfers::new(device, MIDI_INTERFACE, MIDI_IN, READS, PACKET)?;
        let mut input = Self {
            device: Arc::clone(device),
            transfers,
            next: 0,
        };
        for slot in 0..READS {
            input.submit(slot)?;
        }
        Ok(input)
    }

    /// The bytes of the next transfer, or `None` when nothing arrives within
    /// `timeout`.
    pub fn read(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, AudioError> {
        let slot = self.next;
        // Only after a failure below: without this, nothing would ever arrive
        // in this slot again.
        if !self.transfers.is_on_its_way(slot) {
            self.submit(slot)?;
        }
        if !self.transfers.ends_within(slot, timeout)? {
            return Ok(None);
        }
        let read = match self.transfers.finish(slot)? {
            Ended::Well(bytes) => Ok(self.take(slot, bytes)),
            Ended::Badly(error) => Err(self.device.explain(error)),
        };
        self.submit(slot)?;
        self.next = (slot + 1) % READS;
        read.map(Some)
    }

    fn take(&self, slot: usize, bytes: usize) -> Vec<u8> {
        let start = self.transfers.memory(slot).cast_const();
        // SAFETY: the slot has `PACKET` bytes of memory, its transfer is over,
        // so nobody writes to them, and `&self` keeps a new one from starting.
        let memory = unsafe { std::slice::from_raw_parts(start, bytes.min(PACKET)) };
        memory.to_vec()
    }

    fn submit(&mut self, slot: usize) -> Result<(), AudioError> {
        self.transfers.prepare(slot)?;
        // SAFETY: the slot has no transfer on its way, so its `PACKET` bytes
        // and its OVERLAPPED are free. They stay in place until `Transfers`
        // has seen the transfer end. The length may be null with an
        // OVERLAPPED, as the result tells it.
        let submitted = unsafe {
            WinUsb_ReadPipe(
                self.transfers.interface(),
                MIDI_IN,
                self.transfers.memory(slot),
                PACKET as u32,
                ptr::null_mut(),
                self.transfers.overlapped(slot),
            )
        };
        self.transfers.submitted(slot, submitted, "WinUsb_ReadPipe")
    }
}
