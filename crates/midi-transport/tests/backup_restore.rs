//! A complete backup and restore of the 32 user patches, through the
//! loopback transport and the SH-201 emulator.

use std::error::Error;
use std::time::Duration;

use midi_transport::{Device, Loopback, MidiTransport};
use sh201_core::map::{PATCH_SPAN, PatchBlock, PatchSlot, Tone, UserPatch};
use sh201_core::params::{find, tone};
use sh201_core::patch::Patch;
use sh201_core::sysex::{DataRequest, DeviceId, Message, parse};
use sh201_core::syx;
use sh201_emulator::{Emulator, Timing};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const MS: Duration = Duration::from_millis(1);

/// The emulator, connected as a loopback device.
struct Synth(Emulator);

impl Device for Synth {
    fn receive(&mut self, at: Duration, message: &[u8]) -> Vec<(Duration, Vec<u8>)> {
        self.0
            .receive(at, message)
            .into_iter()
            .map(|reply| (reply.delay, reply.bytes))
            .collect()
    }
}

/// An emulator whose 32 user patches all differ.
fn synth_with_distinct_patches() -> TestResult<Emulator> {
    let cutoff = find(tone::PARAMS, "filter_cutoff").ok_or("no filter_cutoff parameter")?;
    let mut synth = Emulator::new();
    for patch in UserPatch::all() {
        let mut data = Patch::new();
        data.set_name(&format!("Patch {:02}", patch.number()))?;
        data.set(
            PatchBlock::Tone(Tone::Upper),
            cutoff,
            u16::from(patch.number()) * 3,
        )?;
        synth.set_patch(PatchSlot::User(patch), data);
    }
    Ok(synth)
}

/// Reads all user patches with one RQ1 each and returns them as a .syx file.
fn backup(transport: &mut impl MidiTransport) -> TestResult<Vec<u8>> {
    let mut messages = Vec::new();
    for patch in UserPatch::all() {
        let request =
            DataRequest::new(DeviceId::DEFAULT, PatchSlot::User(patch).base(), PATCH_SPAN)?;
        transport.send(&request.to_bytes())?;
        while let Some(bytes) = transport.receive(100 * MS)? {
            messages.push(parse(&bytes)?);
        }
    }
    Ok(syx::write(&messages))
}

/// Sends every message of a .syx file, `gap` apart.
fn restore(loopback: &mut Loopback<Synth>, file: &[u8], gap: Duration) -> TestResult {
    for message in syx::read(file).messages {
        loopback.send(&message.to_bytes())?;
        loopback.wait(gap);
    }
    Ok(())
}

#[test]
fn a_32_patch_backup_restores_byte_for_byte() -> TestResult {
    let mut source = Loopback::new(Synth(synth_with_distinct_patches()?));
    let file = backup(&mut source)?;
    let contents = syx::read(&file);
    assert_eq!(contents.messages.len(), 32 * 22);
    assert!(
        contents
            .messages
            .iter()
            .all(|message| matches!(message, Message::DataSet(_)))
    );

    let mut target = Loopback::new(Synth(Emulator::new()));
    restore(&mut target, &file, 20 * MS)?;
    assert_eq!(backup(&mut target)?, file);
    Ok(())
}

#[test]
fn a_restore_that_is_too_fast_loses_data() -> TestResult {
    let file = backup(&mut Loopback::new(Synth(synth_with_distinct_patches()?)))?;
    // HW-UNVERIFIED: the real receive limit is unknown; 10 ms is an example.
    let slow_synth = Emulator::with_timing(Timing {
        min_receive_gap: Some(10 * MS),
        ..Timing::default()
    });
    let mut target = Loopback::new(Synth(slow_synth));
    restore(&mut target, &file, 5 * MS)?;
    assert!(target.device().0.dropped_writes() > 0);
    Ok(())
}
