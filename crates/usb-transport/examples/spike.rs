//! Hardware session 2 spike (Task 15). It talks USB-MIDI to the SH-201
//! through nusb or rusb, to compare the two crates under WinUSB on Windows.
//! It only reads: it sends an Identity Request or an RQ1 data request, and
//! listens.
//!
//! ```text
//! spike list
//! spike identity  [--lib nusb|rusb] [--alt 0|1]
//! spike read      [--lib nusb|rusb] [--alt 0|1] [--patch 1-32] [--compare FILE]
//! spike temporary [--lib nusb|rusb] [--alt 0|1]
//! spike system    [--lib nusb|rusb] [--alt 0|1]
//! spike monitor   [--lib nusb|rusb] [--alt 0|1] [--seconds N]
//! spike hold      [--lib nusb|rusb] [--seconds N]
//! ```
//!
//! `--alt 1` reads through the interrupt IN endpoint, as Linux does. On Linux
//! the spike detaches the kernel driver from the MIDI interface, so it needs
//! root.

use std::collections::BTreeMap;
use std::error::Error;
use std::io::{ErrorKind, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use nusb::MaybeFuture;
use nusb::transfer::{Bulk, In, Interrupt, Out};
use sh201_core::cc;
use sh201_core::map::{
    PATCH_SPAN, PatchBlock, PatchSlot, SYSTEM_COMMON, SYSTEM_COMMON_SIZE, UserPatch,
};
use sh201_core::params::table;
use sh201_core::patch::Patch;
use sh201_core::sysex::{DataRequest, DataSet, DeviceId, Message, identity_request, parse};
use usb_transport::{Unpacker, pack};

type SpikeResult<T = ()> = Result<T, Box<dyn Error>>;

const USAGE: &str = "usage: spike list | identity | read | temporary | system | monitor | hold \
                     [--lib nusb|rusb] [--alt 0|1] [--patch 1-32] [--compare FILE] [--seconds N]";

const ROLAND: u16 = 0x0582;
const SH201: u16 = 0x00AD;
const MIDI_INTERFACE: u8 = 2;
const MIDI_OUT: u8 = 0x03;
const MIDI_IN: u8 = 0x84;
/// Packet size of both MIDI endpoints (hardware session 1).
const MAX_PACKET: usize = 32;
/// How long one read waits for data.
const POLL: Duration = Duration::from_millis(50);
/// A request counts as answered when nothing new arrives for this long.
const IDLE: Duration = Duration::from_secs(1);
const BLOCKS_PER_PATCH: usize = 22;
const ACTIVE_SENSING: u8 = 0xFE;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> SpikeResult {
    let mut args = std::env::args().skip(1);
    let command = args.next().ok_or(USAGE)?;
    let options = Options::parse(args)?;
    if command == "list" {
        return list();
    }
    let lib = match options.lib {
        Lib::Nusb => "nusb",
        Lib::Rusb => "rusb",
    };
    println!("{lib}, alt setting {}", options.alt);
    let opening = Instant::now();
    let mut link: Box<dyn Link> = match options.lib {
        Lib::Nusb => Box::new(NusbLink::open(options.alt)?),
        Lib::Rusb => Box::new(RusbLink::open(options.alt)?),
    };
    println!("  opened in {} ms", opening.elapsed().as_millis());
    match command.as_str() {
        "identity" => identity(link.as_mut()),
        "read" => read(link.as_mut(), &options),
        "temporary" => temporary(link.as_mut()),
        "system" => system(link.as_mut()),
        "monitor" => monitor(link.as_mut(), options.seconds),
        "hold" => {
            println!(
                "Holding the MIDI interface for {} s. Start a second spike now.",
                options.seconds
            );
            std::thread::sleep(Duration::from_secs(options.seconds));
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}

#[derive(Debug, Clone, Copy)]
enum Lib {
    Nusb,
    Rusb,
}

struct Options {
    lib: Lib,
    alt: u8,
    patch: u8,
    compare: Option<PathBuf>,
    seconds: u64,
}

impl Options {
    fn parse(mut args: impl Iterator<Item = String>) -> SpikeResult<Self> {
        let mut options = Self {
            lib: Lib::Nusb,
            alt: 0,
            patch: 1,
            compare: None,
            seconds: 20,
        };
        while let Some(flag) = args.next() {
            let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
            match flag.as_str() {
                "--lib" if value == "nusb" => options.lib = Lib::Nusb,
                "--lib" if value == "rusb" => options.lib = Lib::Rusb,
                "--alt" if value == "0" || value == "1" => options.alt = value.parse()?,
                "--patch" => options.patch = value.parse()?,
                "--compare" => options.compare = Some(PathBuf::from(value)),
                "--seconds" => options.seconds = value.parse()?,
                _ => return Err(format!("unknown option: {flag} {value}\n{USAGE}").into()),
            }
        }
        Ok(options)
    }
}

/// The SH-201's MIDI interface, opened through one of the two crates.
trait Link {
    fn write(&mut self, bytes: &[u8]) -> SpikeResult;
    /// The bytes of the next transfer, or nothing after about [`POLL`].
    fn read(&mut self) -> SpikeResult<Vec<u8>>;
}

struct NusbLink {
    _interface: nusb::Interface,
    writer: nusb::io::EndpointWrite<Bulk>,
    reader: Box<dyn Read>,
}

impl NusbLink {
    fn open(alt: u8) -> SpikeResult<Self> {
        let info = nusb::list_devices()
            .wait()?
            .find(|info| info.vendor_id() == ROLAND && info.product_id() == SH201)
            .ok_or("no SH-201 found")?;
        let device = info.open().wait()?;
        #[cfg(target_os = "linux")]
        let interface = device.detach_and_claim_interface(MIDI_INTERFACE).wait()?;
        #[cfg(not(target_os = "linux"))]
        let interface = device.claim_interface(MIDI_INTERFACE).wait()?;
        if alt != 0 {
            interface.set_alt_setting(alt).wait()?;
        }
        let writer = interface
            .endpoint::<Bulk, Out>(MIDI_OUT)?
            .writer(MAX_PACKET)
            .with_write_timeout(Duration::from_secs(1));
        let reader: Box<dyn Read> = if alt == 0 {
            Box::new(
                interface
                    .endpoint::<Bulk, In>(MIDI_IN)?
                    .reader(MAX_PACKET)
                    .with_num_transfers(8)
                    .with_read_timeout(POLL),
            )
        } else {
            Box::new(
                interface
                    .endpoint::<Interrupt, In>(MIDI_IN)?
                    .reader(MAX_PACKET)
                    .with_num_transfers(8)
                    .with_read_timeout(POLL),
            )
        };
        Ok(Self {
            _interface: interface,
            writer,
            reader,
        })
    }
}

impl Link for NusbLink {
    fn write(&mut self, bytes: &[u8]) -> SpikeResult {
        self.writer.write_all(bytes)?;
        self.writer.flush()?;
        Ok(())
    }

    fn read(&mut self) -> SpikeResult<Vec<u8>> {
        let mut buffer = [0; MAX_PACKET];
        match self.reader.read(&mut buffer) {
            Ok(count) => Ok(buffer[..count].to_vec()),
            Err(error) if error.kind() == ErrorKind::TimedOut => Ok(Vec::new()),
            Err(error) => Err(error.into()),
        }
    }
}

struct RusbLink {
    handle: rusb::DeviceHandle<rusb::GlobalContext>,
    interrupt: bool,
}

impl RusbLink {
    fn open(alt: u8) -> SpikeResult<Self> {
        let device = rusb::devices()?
            .iter()
            .find(|device| {
                device.device_descriptor().is_ok_and(|descriptor| {
                    descriptor.vendor_id() == ROLAND && descriptor.product_id() == SH201
                })
            })
            .ok_or("no SH-201 found")?;
        let handle = device.open()?;
        // On Linux, libusb detaches snd-usb-audio from the interface. Other
        // systems do not support this, which is fine.
        let _unsupported = handle.set_auto_detach_kernel_driver(true);
        handle.claim_interface(MIDI_INTERFACE)?;
        if alt != 0 {
            handle.set_alternate_setting(MIDI_INTERFACE, alt)?;
        }
        Ok(Self {
            handle,
            interrupt: alt != 0,
        })
    }
}

impl Link for RusbLink {
    fn write(&mut self, bytes: &[u8]) -> SpikeResult {
        let written = self
            .handle
            .write_bulk(MIDI_OUT, bytes, Duration::from_secs(1))?;
        if written == bytes.len() {
            Ok(())
        } else {
            Err(format!("only {written} of {} bytes were written", bytes.len()).into())
        }
    }

    fn read(&mut self) -> SpikeResult<Vec<u8>> {
        let mut buffer = [0; MAX_PACKET];
        let result = if self.interrupt {
            self.handle.read_interrupt(MIDI_IN, &mut buffer, POLL)
        } else {
            self.handle.read_bulk(MIDI_IN, &mut buffer, POLL)
        };
        match result {
            Ok(count) => Ok(buffer[..count].to_vec()),
            Err(rusb::Error::Timeout) => Ok(Vec::new()),
            Err(error) => Err(error.into()),
        }
    }
}

/// Everything that arrived while listening.
#[derive(Default)]
struct Received {
    /// Complete messages, without Active Sensing.
    messages: Vec<Vec<u8>>,
    /// When each message arrived, counted from the request.
    times: Vec<Duration>,
    transfers: usize,
    bytes: usize,
    /// Packets per header byte: the cable number and the Code Index Number.
    headers: BTreeMap<u8, usize>,
    active_sensing: usize,
}

impl Received {
    fn data_sets(&self) -> Vec<DataSet> {
        self.messages
            .iter()
            .filter_map(|message| match parse(message) {
                Ok(Message::DataSet(set)) => Some(set),
                _ => None,
            })
            .collect()
    }

    fn print_summary(&self) {
        println!(
            "  {} messages in {} transfers, {} bytes; Active Sensing: {}",
            self.messages.len(),
            self.transfers,
            self.bytes,
            self.active_sensing
        );
        if let (Some(first), Some(last)) = (self.times.first(), self.times.last()) {
            println!(
                "  first message after {} ms, last after {} ms",
                first.as_millis(),
                last.as_millis()
            );
        }
        let headers: Vec<String> = self
            .headers
            .iter()
            .map(|(header, count)| format!("{header:02X}x{count}"))
            .collect();
        println!("  packet headers (cable and CIN): {}", headers.join(" "));
    }
}

/// Sends `request` and collects what arrives, until `done` says so or
/// nothing new arrives for [`IDLE`].
fn listen(
    link: &mut dyn Link,
    request: &[u8],
    done: impl Fn(&Received) -> bool,
) -> SpikeResult<Received> {
    let mut received = Received::default();
    let mut unpacker = Unpacker::default();
    let mut partial = Vec::new();
    let start = Instant::now();
    link.write(pack(request)?.as_flattened())?;
    let mut last_progress = Instant::now();
    while !done(&received) && last_progress.elapsed() < IDLE {
        let bytes = link.read()?;
        if bytes.is_empty() {
            continue;
        }
        received.transfers += 1;
        received.bytes += bytes.len();
        partial.extend_from_slice(&bytes);
        let whole = partial.len() / 4 * 4;
        let (packets, _none) = partial[..whole].as_chunks::<4>();
        for packet in packets {
            *received.headers.entry(packet[0]).or_default() += 1;
        }
        for message in unpacker.push_transfer(&partial[..whole]) {
            if message == [ACTIVE_SENSING] {
                received.active_sensing += 1;
            } else {
                received.times.push(start.elapsed());
                received.messages.push(message);
                last_progress = Instant::now();
            }
        }
        partial.drain(..whole);
    }
    Ok(received)
}

fn identity(link: &mut dyn Link) -> SpikeResult {
    let is_reply = |message: &Vec<u8>| matches!(parse(message), Ok(Message::IdentityReply(_)));
    let received = listen(link, &identity_request(DeviceId::BROADCAST), |received| {
        received.messages.iter().any(is_reply)
    })?;
    received.print_summary();
    let reply = received
        .messages
        .iter()
        .find_map(|message| match parse(message) {
            Ok(Message::IdentityReply(reply)) => Some((message, reply)),
            _ => None,
        })
        .ok_or("no identity reply")?;
    println!(
        "  identity reply: {} (an SH-201: {})",
        hex(reply.0),
        if reply.1.is_sh201() { "yes" } else { "no" }
    );
    Ok(())
}

/// Reads a whole patch with one RQ1. Returns the raw DT1 messages and the patch.
fn read_patch(link: &mut dyn Link, slot: PatchSlot) -> SpikeResult<(Vec<u8>, Patch)> {
    let request = DataRequest::new(DeviceId::DEFAULT, slot.base(), PATCH_SPAN)?.to_bytes();
    let received = listen(link, &request, |received| {
        received.data_sets().len() >= BLOCKS_PER_PATCH
    })?;
    received.print_summary();
    let sets = received.data_sets();
    println!(
        "  DT1 messages: {} of {BLOCKS_PER_PATCH}; other or damaged messages: {}",
        sets.len(),
        received.messages.len() - sets.len()
    );
    let patch = Patch::from_messages(slot, &sets)?;
    let raw = received
        .messages
        .iter()
        .filter(|message| matches!(parse(message), Ok(Message::DataSet(_))))
        .flatten()
        .copied()
        .collect();
    Ok((raw, patch))
}

fn read(link: &mut dyn Link, options: &Options) -> SpikeResult {
    let patch = UserPatch::new(options.patch).ok_or("--patch must be 1 to 32")?;
    println!("Reading user patch {}", patch.label());
    let (raw, _patch) = read_patch(link, PatchSlot::User(patch))?;
    println!("  all {BLOCKS_PER_PATCH} blocks complete");
    if let Some(file) = &options.compare {
        let expected = std::fs::read(file)?;
        if raw == expected {
            println!("  identical to {}", file.display());
        } else {
            let at = raw
                .iter()
                .zip(&expected)
                .position(|(here, there)| here != there)
                .unwrap_or(raw.len().min(expected.len()));
            println!(
                "  differs from {} at byte {at} ({} bytes here, {} there)",
                file.display(),
                raw.len(),
                expected.len()
            );
        }
    }
    Ok(())
}

/// Prints every parameter of the temporary patch, to see what a panel
/// setting stores.
fn temporary(link: &mut dyn Link) -> SpikeResult {
    println!("Reading the temporary patch");
    let (_raw, patch) = read_patch(link, PatchSlot::Temporary)?;
    for block in PatchBlock::all() {
        for param in table(block) {
            if let Some(value) = patch.get(block, param) {
                println!(
                    "  {:<16} {:<28} {value:>4}  {}",
                    format!("{block:?}"),
                    param.id,
                    param.format(value)
                );
            }
        }
    }
    Ok(())
}

/// Prints the 33 System Common bytes. Offset 0x11 is Transmit Edit Data and
/// 0x14 Transmit Program Change (0 = OFF).
fn system(link: &mut dyn Link) -> SpikeResult {
    println!("Reading System Common");
    let size = u32::try_from(SYSTEM_COMMON_SIZE)?;
    let request = DataRequest::new(DeviceId::DEFAULT, SYSTEM_COMMON, size)?.to_bytes();
    let received = listen(link, &request, |received| !received.data_sets().is_empty())?;
    received.print_summary();
    let set = received
        .data_sets()
        .into_iter()
        .next()
        .ok_or("no System Common data")?;
    for (offset, value) in set.data().iter().enumerate() {
        println!("  0x{offset:02X} = {value}");
    }
    Ok(())
}

/// Prints every message that arrives, to see what the panel sends.
fn monitor(link: &mut dyn Link, seconds: u64) -> SpikeResult {
    println!("Listening for {seconds} s");
    let mut unpacker = Unpacker::default();
    let mut partial = Vec::new();
    let mut active_sensing = 0;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(seconds) {
        partial.extend_from_slice(&link.read()?);
        let whole = partial.len() / 4 * 4;
        for message in unpacker.push_transfer(&partial[..whole]) {
            if message == [ACTIVE_SENSING] {
                active_sensing += 1;
            } else {
                println!(
                    "{:>7} ms  {}{}",
                    start.elapsed().as_millis(),
                    hex(&message),
                    describe(&message)
                );
            }
        }
        partial.drain(..whole);
    }
    println!("Active Sensing messages: {active_sensing}");
    Ok(())
}

fn describe(message: &[u8]) -> String {
    match message {
        [status, number, value] if status & 0xF0 == 0xB0 => {
            let target = cc::target(*number).map_or_else(
                || "not in the CC map".to_string(),
                |target| format!("{:?} {}", target.block, target.param),
            );
            format!(
                "  CC {number} = {value} on channel {}: {target}",
                (status & 0x0F) + 1
            )
        }
        _ => match parse(message) {
            Ok(Message::DataSet(set)) => {
                format!("  DT1 to {}, {} bytes", set.address(), set.data().len())
            }
            _ => String::new(),
        },
    }
}

fn list() -> SpikeResult {
    let mut found = false;
    for info in nusb::list_devices().wait()? {
        if info.vendor_id() != ROLAND {
            continue;
        }
        found = true;
        print!(
            "{:04X}:{:04X} {:?}, bus {}, port {:?}",
            info.vendor_id(),
            info.product_id(),
            info.product_string().unwrap_or("?"),
            info.bus_id(),
            info.port_chain()
        );
        #[cfg(target_os = "windows")]
        print!(
            ", driver {:?}, instance {:?}",
            info.driver().unwrap_or("none"),
            info.instance_id()
        );
        println!();
    }
    if !found {
        println!(
            "No Roland USB device found. On Windows a device without a driver may not \
             be listed: check Device Manager."
        );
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
