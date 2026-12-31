//! What `midi_check` and `usb_check` share: reading and checking a backup
//! folder, writing it to the SH-201's user patches, reading them back, and
//! listening. Both include this file with `#[path]`, so it works over any
//! `MidiTransport`: midir's ports or USB.
//!
//! A backup folder holds `user-01.syx` to `user-32.syx`.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use midi_transport::{MidiTransport, TransportError};
use sh201_core::map::{PATCH_SPAN, PatchSlot, UserPatch};
use sh201_core::patch::Patch;
use sh201_core::sysex::{DataRequest, DeviceId, Message, parse};

pub type CheckResult<T = ()> = Result<T, Box<dyn Error>>;

/// The DT1 messages of one patch.
pub const BLOCKS_PER_PATCH: usize = 22;
/// The pause after each DT1 message of a restore. The SH-201 itself sends
/// its blocks about 24 ms apart (hardware session 2); this is well above.
pub const RESTORE_GAP: Duration = Duration::from_millis(40);
/// The extra pause after each patch of a restore.
pub const PATCH_PAUSE: Duration = Duration::from_millis(250);

/// Reads the 32 files of a backup folder, and checks that each holds exactly
/// its own user patch and nothing else.
pub fn load_backup(folder: &Path) -> CheckResult<Vec<(UserPatch, Patch)>> {
    UserPatch::all()
        .map(|patch| {
            let file = folder.join(file_name(patch));
            let bytes =
                std::fs::read(&file).map_err(|error| format!("{}: {error}", file.display()))?;
            let data = Patch::from_syx(PatchSlot::User(patch), &bytes)
                .map_err(|error| format!("{}: {error}", file.display()))?;
            Ok((patch, data))
        })
        .collect()
}

fn file_name(patch: UserPatch) -> String {
    format!("user-{:02}.syx", patch.number())
}

/// Checks a backup folder without the synth, for `check-files`.
pub fn check_files(folder: &Path) -> CheckResult {
    load_backup(folder)?;
    println!("all 32 files hold exactly their own user patch");
    Ok(())
}

/// Writes the 32 user patches of a backup folder. Every file is checked
/// before anything is written. The messages are built anew from the checked
/// data, so they address only the patch's own blocks, and go out one at a
/// time with `gap` after each.
pub fn restore(transport: &mut impl MidiTransport, folder: &Path, gap: Duration) -> CheckResult {
    let patches = load_backup(folder)?;
    println!(
        "all 32 files hold exactly their own user patch; writing with {} ms after each message",
        gap.as_millis()
    );
    let start = Instant::now();
    for (patch, data) in &patches {
        for message in data.to_messages(PatchSlot::User(*patch), DeviceId::DEFAULT) {
            transport.send(&message.to_bytes())?;
            std::thread::sleep(gap);
        }
        std::thread::sleep(PATCH_PAUSE);
        println!(
            "{:>7} ms  wrote user-{:02}",
            start.elapsed().as_millis(),
            patch.number()
        );
    }
    println!(
        "restored 32 patches in {:.1} s",
        start.elapsed().as_secs_f32()
    );
    Ok(())
}

/// Reads all 32 user patches, one RQ1 each, and counts how many are complete
/// and how many match the reference backup. `to` is a new folder to keep the
/// complete ones in.
pub fn backup(
    transport: &mut impl MidiTransport,
    compare: Option<PathBuf>,
    to: Option<PathBuf>,
) -> CheckResult {
    if let Some(folder) = &to {
        // Fails when it exists, so no earlier backup is overwritten.
        std::fs::create_dir(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    }
    let start = Instant::now();
    let mut complete = 0;
    let mut identical = 0;
    for patch in UserPatch::all() {
        let slot = PatchSlot::User(patch);
        transport
            .send(&DataRequest::new(DeviceId::DEFAULT, slot.base(), PATCH_SPAN)?.to_bytes())?;
        let mut raw = Vec::new();
        let mut sets = Vec::new();
        while sets.len() < BLOCKS_PER_PATCH {
            let Some(message) = transport.receive(Duration::from_secs(1))? else {
                break;
            };
            if let Ok(Message::DataSet(set)) = parse(&message) {
                raw.extend_from_slice(&message);
                sets.push(set);
            }
        }
        if Patch::from_messages(slot, &sets).is_ok() {
            complete += 1;
            if let Some(folder) = &to {
                std::fs::write(folder.join(file_name(patch)), &raw)?;
            }
        }
        if let Some(folder) = &compare {
            let file = folder.join(file_name(patch));
            if std::fs::read(file).is_ok_and(|expected| expected == raw) {
                identical += 1;
            }
        }
    }
    println!(
        "complete patches: {complete} of 32, in {:.1} s",
        start.elapsed().as_secs_f32()
    );
    if compare.is_some() {
        println!("identical to the reference backup: {identical} of 32");
    }
    Ok(())
}

/// Prints every message that arrives. Unplugging the SH-201 must end it with
/// a disconnect report, not a crash.
pub fn monitor(transport: &mut impl MidiTransport, seconds: u64) -> CheckResult {
    println!("Listening for {seconds} s. Unplug the SH-201's USB cable to test a disconnect.");
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(seconds) {
        match transport.receive(Duration::from_millis(500)) {
            Ok(Some(message)) => {
                println!("{:>7} ms  {}", start.elapsed().as_millis(), hex(&message))
            }
            Ok(None) => {}
            Err(TransportError::Disconnected) => {
                println!(
                    "{:>7} ms  the SH-201 is gone: reported as Disconnected",
                    start.elapsed().as_millis()
                );
                return Ok(());
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

/// The bytes in hex, such as "F0 41 10".
pub fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}
