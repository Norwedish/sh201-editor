//! Hardware check of the midir backend (Task 15, Checkpoint C). `ports`,
//! `backup` and `monitor` only read: they send RQ1 data requests and listen.
//! `restore` writes the 32 user patches from a backup folder, and
//! `check-files` checks such a folder without the synth.
//!
//! ```text
//! midi_check ports
//! midi_check backup      [--port NAME] [--compare DIR]
//! midi_check monitor     [--port NAME] [--seconds N]
//! midi_check check-files --from DIR
//! midi_check restore     --from DIR [--port NAME] [--gap-ms N]
//! ```
//!
//! `--port` is part of the port name, "SH-201" by default. A backup folder
//! holds `user-01.syx` to `user-32.syx`, such as the one
//! `tools/hw-discovery.sh --backup` writes.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use midi_transport::{MidiTransport, MidirTransport, TransportError};
use sh201_core::map::{PATCH_SPAN, PatchSlot, UserPatch};
use sh201_core::patch::Patch;
use sh201_core::sysex::{DataRequest, DeviceId, Message, parse};

type CheckResult<T = ()> = Result<T, Box<dyn Error>>;

const USAGE: &str = "usage: midi_check ports | backup | monitor | check-files | restore \
                     [--port NAME] [--compare DIR] [--seconds N] [--from DIR] [--gap-ms N]";
const BLOCKS_PER_PATCH: usize = 22;
/// The pause after each DT1 message of a restore, as in `usb_check`. The
/// SH-201 itself sends its blocks about 24 ms apart (hardware session 2).
const RESTORE_GAP: Duration = Duration::from_millis(40);
/// The extra pause after each patch of a restore.
const PATCH_PAUSE: Duration = Duration::from_millis(250);

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> CheckResult {
    let mut args = std::env::args().skip(1);
    let command = args.next().ok_or(USAGE)?;
    let mut port = "SH-201".to_string();
    let mut compare = None;
    let mut seconds = 60;
    let mut from = None;
    let mut gap = RESTORE_GAP;
    while let Some(flag) = args.next() {
        let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--port" => port = value,
            "--compare" => compare = Some(PathBuf::from(value)),
            "--seconds" => seconds = value.parse()?,
            "--from" => from = Some(PathBuf::from(value)),
            "--gap-ms" => gap = Duration::from_millis(value.parse()?),
            _ => return Err(format!("unknown option: {flag} {value}\n{USAGE}").into()),
        }
    }
    match command.as_str() {
        "ports" => ports(),
        "backup" => backup(&mut open(&port)?, compare),
        "monitor" => monitor(&mut open(&port)?, seconds),
        "check-files" => {
            load_backup(&from.ok_or("check-files needs --from DIR")?)?;
            println!("all 32 files hold exactly their own user patch");
            Ok(())
        }
        "restore" => {
            let folder = from.ok_or("restore needs --from DIR")?;
            restore(&mut open(&port)?, &folder, gap)
        }
        _ => Err(USAGE.into()),
    }
}

/// Reads the 32 files of a backup folder, and checks that each holds exactly
/// its own user patch and nothing else.
fn load_backup(folder: &Path) -> CheckResult<Vec<(UserPatch, Patch)>> {
    UserPatch::all()
        .map(|patch| {
            let file = folder.join(format!("user-{:02}.syx", patch.number()));
            let bytes =
                std::fs::read(&file).map_err(|error| format!("{}: {error}", file.display()))?;
            let data = Patch::from_syx(PatchSlot::User(patch), &bytes)
                .map_err(|error| format!("{}: {error}", file.display()))?;
            Ok((patch, data))
        })
        .collect()
}

/// Writes the 32 user patches of a backup folder, as `usb_check restore`
/// does. Every file is checked before anything is written. The messages are
/// built anew from the checked data, so they address only the patch's own
/// blocks, and go out one at a time with `gap` after each.
fn restore(transport: &mut MidirTransport, folder: &Path, gap: Duration) -> CheckResult {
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

fn ports() -> CheckResult {
    let names = MidirTransport::port_names()?;
    println!("inputs:");
    for name in names.inputs {
        println!("  {name}");
    }
    println!("outputs:");
    for name in names.outputs {
        println!("  {name}");
    }
    Ok(())
}

fn open(port: &str) -> CheckResult<MidirTransport> {
    let names = MidirTransport::port_names()?;
    let input = names
        .inputs
        .iter()
        .find(|name| name.contains(port))
        .ok_or_else(|| format!("no MIDI input with {port:?} in its name"))?;
    let output = names
        .outputs
        .iter()
        .find(|name| name.contains(port))
        .ok_or_else(|| format!("no MIDI output with {port:?} in its name"))?;
    println!("input {input:?}, output {output:?}");
    Ok(MidirTransport::open(input, output)?)
}

/// Reads all 32 user patches, one RQ1 each, and counts how many are complete
/// and how many match the reference backup.
fn backup(transport: &mut MidirTransport, compare: Option<PathBuf>) -> CheckResult {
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
        }
        if let Some(folder) = &compare {
            let file = folder.join(format!("user-{:02}.syx", patch.number()));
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
fn monitor(transport: &mut MidirTransport, seconds: u64) -> CheckResult {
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

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}
