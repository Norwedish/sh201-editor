//! Hardware check of the midir backend (Task 15, Checkpoint C). `ports`,
//! `backup` and `monitor` only read: they send RQ1 data requests and listen.
//! `restore` writes the 32 user patches from a backup folder, and
//! `check-files` checks such a folder without the synth.
//!
//! ```text
//! midi_check ports
//! midi_check backup      [--port NAME] [--compare DIR] [--to NEW-DIR]
//! midi_check monitor     [--port NAME] [--seconds N]
//! midi_check check-files --from DIR
//! midi_check restore     --from DIR [--port NAME] [--gap-ms N]
//! midi_check temporary   [--port NAME]
//! midi_check burst       [--port NAME] [--gaps-ms 20,10,5,2]
//! midi_check ccmap       [--port NAME]
//! ```
//!
//! `ccmap` writes to the temporary patch too: it sends every value of the
//! Control Changes of four upper-tone parameters whose raw range is not
//! 0–127, reads back the raw value after each, and writes the original patch
//! back.
//!
//! `temporary` reads the temporary patch with one RQ1, as the editor does
//! when it connects (Task 20), and only reads. `burst` writes to the
//! temporary patch: for each gap, it sends one single-parameter DT1 to every
//! upper-tone parameter, reads the patch back to count how many arrived, and
//! writes the original patch back.
//!
//! `--port` is part of the port name, "SH-201" by default. A backup folder
//! holds `user-01.syx` to `user-32.syx`, such as the one
//! `tools/hw-discovery.sh --backup` writes.

// Shared with usb_check, the same checks over USB.
#[path = "shared/backups.rs"]
mod backups;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use backups::{
    BLOCKS_PER_PATCH, CheckResult, PATCH_PAUSE, RESTORE_GAP, backup, check_files, monitor, restore,
};
use midi_transport::{MidiTransport, MidirTransport};
use sh201_core::map::{PATCH_SPAN, PatchBlock, PatchSlot, Tone, locate};
use sh201_core::params::{Param, address, find, tone};
use sh201_core::patch::Patch;
use sh201_core::sysex::{DataRequest, DataSet, DeviceId, Message, parse};

const USAGE: &str = "usage: midi_check ports | backup | monitor | check-files | restore | \
                     temporary | burst [--port NAME] [--compare DIR] [--to DIR] [--seconds N] [--from DIR] \
                     [--gap-ms N] [--gaps-ms LIST]";
const UPPER: PatchBlock = PatchBlock::Tone(Tone::Upper);
/// The five knobs of the editor's live-editing slice (Task 20).
const KNOBS: [&str; 5] = [
    "filter_cutoff",
    "filter_resonance",
    "filter_env_depth",
    "amp_level",
    "amp_overdrive_drive",
];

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
    let mut to = None;
    let mut seconds = 60;
    let mut from = None;
    let mut gap = RESTORE_GAP;
    let mut gaps = vec![20, 10, 5, 2];
    while let Some(flag) = args.next() {
        let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--port" => port = value,
            "--compare" => compare = Some(PathBuf::from(value)),
            "--to" => to = Some(PathBuf::from(value)),
            "--seconds" => seconds = value.parse()?,
            "--from" => from = Some(PathBuf::from(value)),
            "--gap-ms" => gap = Duration::from_millis(value.parse()?),
            "--gaps-ms" => {
                gaps = value.split(',').map(str::parse).collect::<Result<_, _>>()?;
            }
            _ => return Err(format!("unknown option: {flag} {value}\n{USAGE}").into()),
        }
    }
    match command.as_str() {
        "ports" => ports(),
        "backup" => backup(&mut open(&port)?, compare, to),
        "monitor" => monitor(&mut open(&port)?, seconds),
        "check-files" => check_files(&from.ok_or("check-files needs --from DIR")?),
        "restore" => {
            let folder = from.ok_or("restore needs --from DIR")?;
            restore(&mut open(&port)?, &folder, gap)
        }
        "temporary" => temporary(&mut open(&port)?),
        "burst" => burst(&mut open(&port)?, &gaps),
        "ccmap" => cc_map(&mut open(&port)?),
        _ => Err(USAGE.into()),
    }
}

/// Reads the temporary patch with one RQ1, as the editor does when it
/// connects, and shows the editor's five knobs.
fn temporary(transport: &mut MidirTransport) -> CheckResult {
    let start = Instant::now();
    let patch = read_temporary(transport)?;
    println!(
        "read the temporary patch ({} blocks) in {} ms",
        BLOCKS_PER_PATCH,
        start.elapsed().as_millis()
    );
    for id in KNOBS {
        let param = find(tone::PARAMS, id).ok_or("unknown parameter")?;
        let value = patch.get(UPPER, param).ok_or("no value")?;
        println!(
            "  upper {:<22} {value:>4}  {}",
            param.name,
            param.format(value)
        );
    }
    Ok(())
}

/// For each gap: writes one single-parameter DT1 to every upper-tone
/// parameter, each a step away from its value, then reads the temporary
/// patch back and counts the writes that arrived. The original patch is
/// written back after each round.
fn burst(transport: &mut MidirTransport, gaps: &[u64]) -> CheckResult {
    let original = read_temporary(transport)?;
    let params: Vec<&Param> = tone::PARAMS
        .iter()
        .filter(|param| param.max > param.min)
        .collect();
    // Every message is built before anything is sent, so a round cannot stop
    // halfway on a value that does not fit.
    let mut expected = original.clone();
    let mut writes = Vec::new();
    for param in &params {
        let now = original.get(UPPER, param).ok_or("no value")?;
        let value = if now < param.max {
            (now + 1).max(param.min)
        } else {
            param.max - 1
        };
        expected.set(UPPER, param, value)?;
        let data = param.encode(value).ok_or("value out of range")?;
        let target = address(PatchSlot::Temporary, UPPER, param);
        writes.push(DataSet::new(DeviceId::DEFAULT, target, data)?.to_bytes());
    }
    for &gap in gaps {
        let start = Instant::now();
        for write in &writes {
            transport.send(write)?;
            std::thread::sleep(Duration::from_millis(gap));
        }
        let took = start.elapsed().as_millis();
        std::thread::sleep(PATCH_PAUSE);
        let read = read_temporary(transport)?;
        let arrived = params
            .iter()
            .filter(|param| read.get(UPPER, param) == expected.get(UPPER, param))
            .count();
        println!(
            "gap {gap:>3} ms: {arrived} of {} writes arrived, sent in {took} ms",
            params.len()
        );
        write_temporary(transport, &original)?;
    }
    let after = read_temporary(transport)?;
    println!(
        "the temporary patch is back as it was: {}",
        if after == original { "yes" } else { "NO" }
    );
    Ok(())
}

/// For four upper-tone parameters with a CC and a raw range other than
/// 0–127: sends every CC value and reads the raw value the synth stores for
/// it, then writes the original patch back. Prints, per parameter, the CC
/// values that give each raw value.
fn cc_map(transport: &mut MidirTransport) -> CheckResult {
    const MAPPED: [(&str, u8); 4] = [
        ("filter_keyfollow", 30),
        ("filter_env_depth", 81),
        ("osc1_coarse_tune", 20),
        ("osc1_fine_tune", 76),
    ];
    let original = read_temporary(transport)?;
    let block_address = PatchSlot::Temporary.block_address(UPPER);
    let block_size = u32::try_from(UPPER.size())?;
    let request = DataRequest::new(DeviceId::DEFAULT, block_address, block_size)?.to_bytes();
    for (id, cc) in MAPPED {
        let param = find(tone::PARAMS, id).ok_or("unknown parameter")?;
        let mut raw_values = Vec::new();
        for value in 0..=127_u8 {
            transport.send(&[0xB0, cc, value])?;
            std::thread::sleep(Duration::from_millis(10));
            transport.send(&request)?;
            let mut raw = None;
            while raw.is_none() {
                let Some(message) = transport.receive(Duration::from_secs(1))? else {
                    break;
                };
                if let Ok(Message::DataSet(set)) = parse(&message)
                    && set.address() == block_address
                {
                    raw = param.read(set.data());
                }
            }
            raw_values.push(raw.ok_or("no answer to the block request")?);
        }
        println!(
            "{} (CC {cc}, raw {}..{}):",
            param.name, param.min, param.max
        );
        print_runs(&raw_values);
    }
    write_temporary(transport, &original)?;
    let after = read_temporary(transport)?;
    println!(
        "the temporary patch is back as it was: {}",
        if after == original { "yes" } else { "NO" }
    );
    Ok(())
}

/// Prints which CC values gave each raw value, as runs: "cc 0-3 -> 44".
fn print_runs(raw_values: &[u16]) {
    let mut start = 0;
    for index in 1..=raw_values.len() {
        if index == raw_values.len() || raw_values[index] != raw_values[start] {
            let end = index - 1;
            println!("  cc {start:>3}-{end:<3} -> {}", raw_values[start]);
            start = index;
        }
    }
}

/// The temporary patch, read with one RQ1. Only whole blocks of the
/// temporary patch count, so a DT1 from Transmit Edit Data does not.
fn read_temporary(transport: &mut MidirTransport) -> CheckResult<Patch> {
    let request = DataRequest::new(DeviceId::DEFAULT, PatchSlot::Temporary.base(), PATCH_SPAN)?;
    transport.send(&request.to_bytes())?;
    let mut sets = Vec::new();
    while sets.len() < BLOCKS_PER_PATCH {
        let Some(message) = transport.receive(Duration::from_secs(1))? else {
            break;
        };
        if let Ok(Message::DataSet(set)) = parse(&message)
            && locate(set.address()).is_some_and(|location| {
                location.slot == PatchSlot::Temporary
                    && location.offset == 0
                    && set.data().len() == location.block.size()
            })
        {
            sets.push(set);
        }
    }
    Ok(Patch::from_messages(PatchSlot::Temporary, &sets)?)
}

/// Writes a whole patch to the temporary patch, block by block, with the
/// pauses of a restore.
fn write_temporary(transport: &mut MidirTransport, patch: &Patch) -> CheckResult {
    for message in patch.to_messages(PatchSlot::Temporary, DeviceId::DEFAULT) {
        transport.send(&message.to_bytes())?;
        std::thread::sleep(RESTORE_GAP);
    }
    std::thread::sleep(PATCH_PAUSE);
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
