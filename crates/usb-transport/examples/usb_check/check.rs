//! The checks; see `main.rs`.

// Shared with midi_check, the same checks over midir.
#[path = "../../../midi-transport/examples/shared/backups.rs"]
mod backups;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use backups::{CheckResult, RESTORE_GAP, backup, check_files, hex, monitor, restore};
use midi_transport::MidiTransport;
use sh201_core::sysex::{DeviceId, Message, identity_request, parse};
use usb_audio::format::{FRAME_BYTES, MAX_PACKET};
use usb_audio::{AudioError, Device, IsoIn, IsoOut, ProAudio};
use usb_transport::UsbMidiTransport;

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
    let over = Arc::new(AtomicBool::new(false));
    let sound = with_sound.then(|| {
        let over = Arc::clone(&over);
        thread::spawn(move || sound(&device, &over))
    });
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
    over.store(true, Ordering::Relaxed);
    if let Some(sound) = sound {
        sound.join().map_err(|_| "the sound's thread failed")??;
    }
    result
}

/// Receives the synth's sound and sends as much silence, until `over`.
fn sound(device: &Arc<Device>, over: &AtomicBool) -> Result<(), AudioError> {
    let _priority = ProAudio::start()?;
    device.set_alternate(0, 1)?;
    device.set_alternate(1, 1)?;
    let (packets, bad, dry) = silence(device, over)?;
    device.set_alternate(0, 0)?;
    device.set_alternate(1, 0)?;
    println!("sound meanwhile: {packets} packets, {bad} bad, ran dry {dry} times");
    Ok(())
}

fn silence(device: &Arc<Device>, over: &AtomicBool) -> Result<(u64, u64, u64), AudioError> {
    const MARGIN: usize = 4;
    const NOMINAL: usize = 44 * FRAME_BYTES;
    let silence = [0; MAX_PACKET];
    let mut output = IsoOut::new(device, 16)?;
    let mut input = IsoIn::start(device, 16)?;
    let mut received = Vec::with_capacity(MAX_PACKET);
    let (mut packets, mut bad, mut dry) = (0, 0, 0);
    while !over.load(Ordering::Relaxed) {
        received.clear();
        let Some(packet) = input.receive(&mut received, Duration::from_millis(500))? else {
            break;
        };
        packets += 1;
        bad += u64::from(!packet.good);
        if output.waiting()? == 0 {
            // The first packets are not a dropout.
            dry += u64::from(packets > 1);
            for waiting in 0..MARGIN {
                output.send(&silence[..NOMINAL], waiting > 0)?;
            }
        }
        let length = if received.is_empty() {
            NOMINAL
        } else {
            received.len()
        };
        output.send(&silence[..length], true)?;
    }
    Ok((packets, bad + output.failed(), dry))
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
