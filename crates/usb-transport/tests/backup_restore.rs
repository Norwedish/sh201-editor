//! A complete backup and restore of the 32 user patches over the USB
//! transport, with the SH-201 emulator behind a pipe that answers the way
//! the real synth did in hardware session 2: one USB-MIDI event per transfer.

use std::collections::VecDeque;
use std::error::Error;
use std::time::Duration;

use midi_transport::MidiTransport;
use sh201_core::map::{PATCH_SPAN, PatchBlock, PatchSlot, Tone, UserPatch};
use sh201_core::params::{find, tone};
use sh201_core::patch::Patch;
use sh201_core::sysex::{DataRequest, DeviceId, Message, parse};
use sh201_core::syx;
use sh201_emulator::Emulator;
use usb_transport::{Unpacker, UsbError, UsbMidiPipe, UsbMidiTransport, pack};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const MS: Duration = Duration::from_millis(1);
const NOTE_ON: [u8; 3] = [0x90, 0x3C, 0x64];

/// The emulator behind a USB pipe.
struct EmulatorPipe {
    synth: Emulator,
    /// Joins the packets the transport writes into messages.
    unpacker: Unpacker,
    /// Logical time: every message arrives 20 ms after the previous one.
    clock: Duration,
    transfers: VecDeque<Vec<u8>>,
    /// Sends a Note On after every reply and a Clock inside every SysEx
    /// reply, as a synth that is being played would.
    busy_player: bool,
}

impl EmulatorPipe {
    fn new(synth: Emulator) -> Self {
        Self {
            synth,
            unpacker: Unpacker::default(),
            clock: Duration::ZERO,
            transfers: VecDeque::new(),
            busy_player: false,
        }
    }

    fn queue(&mut self, message: &[u8]) -> Result<(), UsbError> {
        let packets = pack(message).map_err(|error| UsbError::Other(error.to_string()))?;
        for (index, packet) in packets.iter().enumerate() {
            self.transfers.push_back(packet.to_vec());
            if self.busy_player && index == 0 && packets.len() > 1 {
                self.transfers.push_back(vec![0x0F, 0xF8, 0x00, 0x00]);
            }
        }
        Ok(())
    }
}

impl UsbMidiPipe for EmulatorPipe {
    fn write(&mut self, data: &[u8]) -> Result<(), UsbError> {
        let (packets, _incomplete) = data.as_chunks::<4>();
        for &packet in packets {
            for message in self.unpacker.push(packet) {
                self.clock += 20 * MS;
                for reply in self.synth.receive(self.clock, &message) {
                    self.queue(&reply.bytes)?;
                    if self.busy_player {
                        self.queue(&NOTE_ON)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn read(&mut self, _timeout: Duration) -> Result<Option<Vec<u8>>, UsbError> {
        Ok(self.transfers.pop_front())
    }
}

/// An emulator whose 32 user patches all differ.
fn synth_with_distinct_patches() -> TestResult<Emulator> {
    let cutoff = find(tone::PARAMS, "filter_cutoff").ok_or("no filter_cutoff parameter")?;
    let mut synth = Emulator::new();
    for patch in UserPatch::all() {
        let mut data = Patch::new();
        data.set_name(&format!("USB {:02}", patch.number()))?;
        data.set(
            PatchBlock::Tone(Tone::Lower),
            cutoff,
            u16::from(patch.number()) * 2,
        )?;
        synth.set_patch(PatchSlot::User(patch), data);
    }
    Ok(synth)
}

/// Reads all user patches with one RQ1 each. Returns the backup as a .syx
/// file and the other messages that arrived meanwhile.
fn backup(transport: &mut impl MidiTransport) -> TestResult<(Vec<u8>, Vec<Vec<u8>>)> {
    let mut sets = Vec::new();
    let mut others = Vec::new();
    for patch in UserPatch::all() {
        let request =
            DataRequest::new(DeviceId::DEFAULT, PatchSlot::User(patch).base(), PATCH_SPAN)?;
        transport.send(&request.to_bytes())?;
        while let Some(bytes) = transport.receive(100 * MS)? {
            match parse(&bytes) {
                Ok(message @ Message::DataSet(_)) => sets.push(message),
                _ => others.push(bytes),
            }
        }
    }
    Ok((syx::write(&sets), others))
}

#[test]
fn a_32_patch_backup_over_usb_restores_byte_for_byte() -> TestResult {
    let mut source = UsbMidiTransport::new(EmulatorPipe::new(synth_with_distinct_patches()?))?;
    let (file, others) = backup(&mut source)?;
    assert_eq!(syx::read(&file).messages.len(), 32 * 22);
    assert!(others.is_empty());

    let mut target = UsbMidiTransport::new(EmulatorPipe::new(Emulator::new()))?;
    for message in syx::read(&file).messages {
        target.send(&message.to_bytes())?;
    }
    assert_eq!(backup(&mut target)?.0, file);
    Ok(())
}

#[test]
fn a_backup_survives_notes_and_clock_from_a_synth_being_played() -> TestResult {
    let mut quiet = UsbMidiTransport::new(EmulatorPipe::new(synth_with_distinct_patches()?))?;
    let (expected, _) = backup(&mut quiet)?;

    let mut pipe = EmulatorPipe::new(synth_with_distinct_patches()?);
    pipe.busy_player = true;
    let mut played = UsbMidiTransport::new(pipe)?;
    let (file, others) = backup(&mut played)?;
    assert_eq!(file, expected);
    // One Note On after each of the 704 replies; every Clock is filtered.
    assert_eq!(others.len(), 32 * 22);
    assert!(others.iter().all(|message| *message == NOTE_ON));
    Ok(())
}
