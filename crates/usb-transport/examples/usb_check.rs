//! Hardware check of the USB transport (Task 16, Checkpoint C). `identity`,
//! `backup` and `monitor` only read: they send an Identity Request or RQ1
//! data requests, and listen. `restore` writes the 32 user patches from a
//! backup folder, and `check-files` checks such a folder without the synth.
//! On Windows the SH-201 needs WinUSB (`docs/design/winusb-setup.md`).
//!
//! ```text
//! usb_check identity
//! usb_check backup      [--compare DIR]
//! usb_check monitor     [--seconds N]
//! usb_check check-files --from DIR
//! usb_check restore     --from DIR [--gap-ms N]
//! ```
//!
//! A backup folder holds `user-01.syx` to `user-32.syx`.

// Shared with midi_check, the same checks over midir.
#[path = "../../midi-transport/examples/shared/backups.rs"]
mod backups;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use backups::{CheckResult, RESTORE_GAP, backup, check_files, hex, monitor, restore};
use midi_transport::MidiTransport;
use sh201_core::sysex::{DeviceId, Message, identity_request, parse};
use usb_transport::UsbMidiTransport;

const USAGE: &str = "usage: usb_check identity | backup | monitor | check-files | restore \
                     [--compare DIR] [--seconds N] [--from DIR] [--gap-ms N]";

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
    let mut from = None;
    let mut gap = RESTORE_GAP;
    while let Some(flag) = args.next() {
        let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--compare" => compare = Some(PathBuf::from(value)),
            "--seconds" => seconds = value.parse()?,
            "--from" => from = Some(PathBuf::from(value)),
            "--gap-ms" => gap = Duration::from_millis(value.parse()?),
            _ => return Err(format!("unknown option: {flag} {value}\n{USAGE}").into()),
        }
    }
    if command == "check-files" {
        return check_files(&from.ok_or("check-files needs --from DIR")?);
    }
    let opening = Instant::now();
    let mut transport = UsbMidiTransport::open()?;
    println!("opened in {} ms", opening.elapsed().as_millis());
    match command.as_str() {
        "identity" => identity(&mut transport),
        "backup" => backup(&mut transport, compare),
        "monitor" => monitor(&mut transport, seconds),
        "restore" => restore(
            &mut transport,
            &from.ok_or("restore needs --from DIR")?,
            gap,
        ),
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
