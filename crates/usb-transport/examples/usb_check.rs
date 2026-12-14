//! Hardware check of the USB transport (Task 16, Checkpoint C). It only
//! reads: it sends an Identity Request or RQ1 data requests, and listens.
//! On Windows the SH-201 needs WinUSB (`docs/design/winusb-setup.md`).
//!
//! ```text
//! usb_check identity
//! usb_check backup  [--compare DIR]
//! usb_check monitor [--seconds N]
//! ```
//!
//! `--compare` points to a backup folder with `user-01.syx` to `user-32.syx`.

use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use midi_transport::{MidiTransport, TransportError};
use sh201_core::map::{PATCH_SPAN, PatchSlot, UserPatch};
use sh201_core::patch::Patch;
use sh201_core::sysex::{DataRequest, DeviceId, Message, identity_request, parse};
use usb_transport::UsbMidiTransport;

type CheckResult<T = ()> = Result<T, Box<dyn Error>>;

const USAGE: &str = "usage: usb_check identity | backup | monitor [--compare DIR] [--seconds N]";
const BLOCKS_PER_PATCH: usize = 22;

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
    let mut compare = None;
    let mut seconds = 60;
    while let Some(flag) = args.next() {
        let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--compare" => compare = Some(PathBuf::from(value)),
            "--seconds" => seconds = value.parse()?,
            _ => return Err(format!("unknown option: {flag} {value}\n{USAGE}").into()),
        }
    }
    let opening = Instant::now();
    let mut transport = UsbMidiTransport::open()?;
    println!("opened in {} ms", opening.elapsed().as_millis());
    match command.as_str() {
        "identity" => identity(&mut transport),
        "backup" => backup(&mut transport, compare),
        "monitor" => monitor(&mut transport, seconds),
        _ => Err(USAGE.into()),
    }
}

fn identity(transport: &mut impl MidiTransport) -> CheckResult {
    for attempt in 1..=2 {
        transport.send(&identity_request(DeviceId::BROADCAST))?;
        while let Some(message) = transport.receive(Duration::from_secs(1))? {
            if let Ok(Message::IdentityReply(reply)) = parse(&message) {
                println!(
                    "identity reply on attempt {attempt}: {} (an SH-201: {})",
                    hex(&message),
                    if reply.is_sh201() { "yes" } else { "no" }
                );
                return Ok(());
            }
        }
    }
    Err("no identity reply".into())
}

/// Reads all 32 user patches, one RQ1 each, and counts how many are complete
/// and how many match the reference backup.
fn backup(transport: &mut impl MidiTransport, compare: Option<PathBuf>) -> CheckResult {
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
fn monitor(transport: &mut impl MidiTransport, seconds: u64) -> CheckResult {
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
