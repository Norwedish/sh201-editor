//! The checks; see `main.rs`.

// Shared with midi_check, the same checks over midir.
#[path = "../../../midi-transport/examples/shared/backups.rs"]
mod backups;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use backups::{CheckResult, RESTORE_GAP, backup, check_files, hex, monitor, restore};
use midi_transport::MidiTransport;
use sh201_core::sysex::{DeviceId, Message, identity_request, parse};
use usb_audio::{Device, Running, SynthSound};
use usb_transport::UsbMidiTransport;

/// Milliseconds of silence waiting to be sent to the synth.
const SOUND_MARGIN: usize = 4;
/// How long the sound may take to notice that the synth is gone.
const SOUND_ENDS: Duration = Duration::from_secs(3);
const USAGE: &str = "usage: usb_check identity | backup | monitor | check-files | restore \
                     [--compare DIR] [--to DIR] [--seconds N] [--from DIR] [--gap-ms N] [--sound]";

pub fn main() -> ExitCode {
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
    let mut to = None;
    let mut seconds = 60;
    let mut from = None;
    let mut gap = RESTORE_GAP;
    let mut with_sound = false;
    while let Some(flag) = args.next() {
        if flag == "--sound" {
            with_sound = true;
            continue;
        }
        let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--compare" => compare = Some(PathBuf::from(value)),
            "--to" => to = Some(PathBuf::from(value)),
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
    let device = Arc::new(Device::open()?);
    let mut transport = UsbMidiTransport::over(Arc::clone(&device))?;
    println!("opened in {} ms", opening.elapsed().as_millis());
    let sound = with_sound
        .then(|| Running::start(SOUND_MARGIN, move || SynthSound::open(&device), |_, _| {}))
        .transpose()?;
    let result = match command.as_str() {
        "identity" => identity(&mut transport),
        "backup" => backup(&mut transport, compare, to),
        "monitor" => monitor(&mut transport, seconds),
        "restore" => restore(
            &mut transport,
            &from.ok_or("restore needs --from DIR")?,
            gap,
        ),
        _ => Err(USAGE.into()),
    };
    if let Some(sound) = sound {
        // Without the synth, the sound ends by itself, and tells why.
        let unplugged = command == "monitor";
        let waiting = Instant::now();
        while unplugged && sound.is_running() && waiting.elapsed() < SOUND_ENDS {
            thread::sleep(Duration::from_millis(10));
        }
        println!("sound meanwhile: {:?}", sound.counters());
        println!("  ended by itself: {}", !sound.is_running());
        if let Err(error) = sound.stop() {
            println!("  because: {error}");
        }
    }
    result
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
