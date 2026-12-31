//! The trial's streams, on the real SH-201.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::{Duration, Instant};

use midi_transport::MidiTransport;
use sh201_core::map::{PATCH_SPAN, PatchSlot};
use sh201_core::sysex::{DataRequest, DeviceId, Message, parse};
use usb_audio::format::{FRAME_BYTES, Pace, SAMPLE_BYTES, SAMPLE_RATE};
use usb_audio::{AudioError, Device, IsoIn, IsoOut, ProAudio, stop_on_ctrl_c, stop_requested};
use usb_transport::{UsbError, UsbMidiPipe, UsbMidiTransport};

use crate::TrialResult;
use crate::options::{Command, Options};
use crate::signal::{FADE_SECONDS, Heard, Tone};

const TO_SYNTH: u8 = 0;
const FROM_SYNTH: u8 = 1;
/// Packets waiting to be received. They cost no latency.
const IN_SLOTS: usize = 16;
/// Room for packets on their way to the synth, more than the largest margin.
const OUT_SLOTS: usize = 64;
/// Without a packet for this long, the stream has stopped.
const SILENT_LINE: Duration = Duration::from_millis(500);
const REPORT_EVERY: Duration = Duration::from_secs(10);
const PATCH_EVERY: Duration = Duration::from_secs(5);
/// A patch has been read when nothing new arrives for this long.
const PATCH_IDLE: Duration = Duration::from_millis(500);
/// ERROR_BUSY: WinUSB gives it now and then for a new alternate setting while
/// another thread uses the MIDI endpoints (seen on 2026-12-31).
const BUSY: u32 = 170;
/// How often a busy WinUSB is asked again, a millisecond apart.
const BUSY_TRIES: u32 = 500;
/// The blocks of a patch, each answered with one message.
const PATCH_BLOCKS: usize = 22;

pub fn run(options: &Options) -> TrialResult {
    let device = Arc::new(Device::open()?);
    if options.command == Command::Info {
        return info(&device);
    }
    stop_on_ctrl_c()?;
    let over = Arc::new(AtomicBool::new(false));
    let helpers = start_helpers(&device, options, &over);
    let result = stream(&device, options);
    over.store(true, Ordering::Relaxed);
    for helper in helpers {
        let _ = helper.join();
    }
    result
}

fn info(device: &Device) -> TrialResult {
    for interface in 0..3 {
        for setting in 0..2 {
            println!("interface {interface}, alternate setting {setting}");
            for pipe in device.pipes(interface, setting)? {
                println!("  {pipe:?}");
            }
        }
    }
    Ok(())
}

/// Selects an alternate setting, and asks again while WinUSB is busy.
fn select(device: &Device, interface: u8, setting: u8) -> Result<(), AudioError> {
    let asked = Instant::now();
    for tries in 1.. {
        match device.set_alternate(interface, setting) {
            Err(AudioError::Windows { code: BUSY, .. }) if tries < BUSY_TRIES => {
                thread::sleep(Duration::from_millis(1));
            }
            result => {
                if tries > 1 {
                    let waited = millis(asked.elapsed());
                    println!("interface {interface} to {setting}: {tries} tries, {waited:.0} ms");
                }
                return result;
            }
        }
    }
    Ok(())
}

/// Sets the sound's interfaces back to silence, however the trial ends.
struct Quiet(Arc<Device>);

impl Drop for Quiet {
    fn drop(&mut self) {
        for interface in [TO_SYNTH, FROM_SYNTH] {
            match select(&self.0, interface, 0) {
                Ok(()) | Err(AudioError::Disconnected) => {}
                Err(error) => eprintln!("interface {interface} was not set back: {error}"),
            }
        }
    }
}

fn stream(device: &Arc<Device>, options: &Options) -> TrialResult {
    let receives = options.command != Command::Send;
    let sends = options.command != Command::Receive;
    // Dropped last, after the streams.
    let _quiet = Quiet(Arc::clone(device));
    // One after the other: both at once can fail with "busy".
    if sends {
        select(device, TO_SYNTH, 1)?;
    }
    if receives {
        select(device, FROM_SYNTH, 1)?;
    }
    let (recorder, writer) = match &options.wav {
        Some(path) if receives => {
            let file = WavFile::create(path)?;
            let (sender, sound) = channel();
            (
                Some(sender),
                Some(thread::spawn(move || file.write(&sound))),
            )
        }
        _ => (None, None),
    };
    let _priority = ProAudio::start()?;
    let mut output = if sends {
        Some(Output::start(device, options)?)
    } else {
        None
    };
    let result = if receives {
        let sent = |frames| match &mut output {
            Some(output) => output.follow(frames),
            None => Ok(()),
        };
        receive(device, options, sent, |sound| {
            if let Some(recorder) = &recorder {
                // Fails only when writing failed, which is reported below.
                let _ = recorder.send(sound.to_vec());
            }
        })
    } else {
        output
            .as_mut()
            .map_or(Ok(()), |output| output.alone(options))
    };
    if let Some(output) = &output {
        output.report();
    }
    drop(recorder);
    if let Some(writer) = writer {
        writer.join().map_err(|_| "writing the WAV file failed")??;
    }
    result
}

/// Receives until the time is over or Ctrl+C. `sent` gets the frames of every
/// packet, so that as many can go back.
fn receive(
    device: &Arc<Device>,
    options: &Options,
    mut sent: impl FnMut(usize) -> Result<(), AudioError>,
    record: impl Fn(&[u8]),
) -> TrialResult {
    let mut input = IsoIn::start(device, IN_SLOTS)?;
    let mut heard = Heard::default();
    let mut lengths = BTreeMap::<usize, u64>::new();
    let (mut packets, mut bad, mut restarts, mut latest) = (0u64, 0u64, 0u64, 0usize);
    let mut longest = Duration::ZERO;
    let mut sound = Vec::with_capacity(usb_audio::format::MAX_PACKET);
    let mut pace = Pace::default();
    // The rate counts from the first packet, which itself does not count.
    let mut started: Option<(Instant, u64)> = None;
    let mut last = Instant::now();
    let mut next_report = Instant::now() + REPORT_EVERY;
    let end = Instant::now() + Duration::from_secs(options.seconds);
    let result = loop {
        if stop_requested() || Instant::now() >= end {
            break Ok(());
        }
        sound.clear();
        let received = match input.receive(&mut sound, SILENT_LINE) {
            Ok(Some(received)) => received,
            Ok(None) => break Err("nothing arrives from the synth any more".into()),
            Err(error) => break Err(error.into()),
        };
        let now = Instant::now();
        if packets > 0 {
            longest = longest.max(now - last);
        }
        last = now;
        packets += 1;
        latest = latest.max(received.waiting);
        restarts += u64::from(received.restarted);
        if received.good {
            *lengths.entry(sound.len()).or_default() += 1;
        } else {
            bad += 1;
        }
        let frames = match sound.len() / FRAME_BYTES {
            0 => pace.next_frames(),
            frames => frames,
        };
        if let Err(error) = sent(frames) {
            break Err(error.into());
        }
        heard.listen(&sound);
        record(&sound);
        started.get_or_insert((now, heard.frames));
        if now >= next_report {
            next_report += REPORT_EVERY;
            println!("  {packets} packets, {bad} bad, {restarts} restarts, up to {latest} late");
        }
    };
    println!("From the synth:");
    println!("  packets: {packets}, bad: {bad}, restarts: {restarts}");
    println!("  bytes per packet: {lengths:?}");
    println!("  longest wait between packets: {:.1} ms", millis(longest));
    println!("  most packets already waiting: {latest}");
    if let Some((first, before)) = started {
        let seconds = (last - first).as_secs_f64();
        if seconds > 0.0 {
            let rate = (heard.frames - before) as f64 / seconds;
            let off = (rate / f64::from(SAMPLE_RATE) - 1.0) * 1e6;
            println!("  sample rate: {rate:.2} Hz by the PC's clock ({off:+.0} ppm)");
        }
    }
    let [left, right] = heard.peak_dbfs();
    println!("  highest level: {left:.1} dBFS left, {right:.1} dBFS right");
    println!("  440 Hz in it: {:.1} dBFS", heard.tone_dbfs());
    result
}

/// The sound to the synth, and what became of it.
struct Output {
    stream: IsoOut,
    tone: Tone,
    pace: Pace,
    packet: Vec<u8>,
    margin: usize,
    /// When the tone starts to fade out, to be silent at the end.
    fades_at: Instant,
    packets: u64,
    ran_dry: u64,
    fewest: usize,
}

impl Output {
    fn start(device: &Arc<Device>, options: &Options) -> Result<Self, AudioError> {
        let mut output = Self {
            stream: IsoOut::new(device, OUT_SLOTS)?,
            tone: Tone::new(options.tone),
            pace: Pace::default(),
            packet: Vec::with_capacity(usb_audio::format::MAX_PACKET),
            margin: options.margin,
            fades_at: Instant::now()
                + Duration::from_secs(options.seconds)
                    .saturating_sub(Duration::from_secs_f64(FADE_SECONDS)),
            packets: 0,
            ran_dry: 0,
            fewest: usize::MAX,
        };
        output.fill_margin()?;
        Ok(output)
    }

    /// Starts the stream, with the margin's packets waiting.
    fn fill_margin(&mut self) -> Result<(), AudioError> {
        for packet in 0..self.margin {
            let frames = self.pace.next_frames();
            self.tone.fill(&mut self.packet, frames);
            self.stream.send(&self.packet, packet > 0)?;
            self.packets += 1;
        }
        Ok(())
    }

    /// Sends one packet of `frames` frames after those that wait, or starts
    /// again when none did.
    fn follow(&mut self, frames: usize) -> Result<(), AudioError> {
        if Instant::now() >= self.fades_at {
            self.tone.end();
        }
        let waiting = self.stream.waiting()?;
        self.fewest = self.fewest.min(waiting);
        if waiting == 0 {
            self.ran_dry += 1;
            return self.fill_margin();
        }
        self.tone.fill(&mut self.packet, frames);
        match self.stream.send(&self.packet, true) {
            Ok(()) => {
                self.packets += 1;
                Ok(())
            }
            Err(AudioError::Disconnected) => Err(AudioError::Disconnected),
            // It ran dry between counting and sending.
            Err(_) => {
                self.ran_dry += 1;
                self.fill_margin()
            }
        }
    }

    /// Sends without receiving, at the pace of the packets being sent.
    fn alone(&mut self, options: &Options) -> TrialResult {
        let end = Instant::now() + Duration::from_secs(options.seconds);
        let mut next_report = Instant::now() + REPORT_EVERY;
        loop {
            let now = Instant::now();
            if stop_requested() || now >= end {
                self.tone.end();
                if self.tone.is_silent() {
                    return Ok(());
                }
            }
            if now >= next_report {
                next_report += REPORT_EVERY;
                println!("  {} packets, ran dry {} times", self.packets, self.ran_dry);
            }
            if self.stream.waiting()? >= self.margin {
                self.stream.wait(SILENT_LINE)?;
            } else {
                let frames = self.pace.next_frames();
                self.follow(frames)?;
            }
        }
    }

    fn report(&self) {
        println!("To the synth, with a margin of {} ms:", self.margin);
        println!(
            "  packets: {}, bad: {}, ran dry: {} times",
            self.packets,
            self.stream.failed(),
            self.ran_dry
        );
        if self.fewest != usize::MAX {
            println!("  fewest packets waiting: {}", self.fewest);
        }
    }
}

/// Reads MIDI and keeps the PC busy meanwhile, if asked.
fn start_helpers(
    device: &Arc<Device>,
    options: &Options,
    over: &Arc<AtomicBool>,
) -> Vec<thread::JoinHandle<()>> {
    let mut helpers = Vec::new();
    if options.midi {
        let (device, over) = (Arc::clone(device), Arc::clone(over));
        helpers.push(thread::spawn(move || {
            if let Err(error) = read_patches(device, &over) {
                println!("MIDI failed: {error}");
            }
        }));
    }
    if options.busy {
        let processors = thread::available_parallelism().map_or(1, usize::from);
        for _ in 0..processors {
            let over = Arc::clone(over);
            helpers.push(thread::spawn(move || {
                let mut number = 1u64;
                while !over.load(Ordering::Relaxed) {
                    number = std::hint::black_box(number.wrapping_mul(6_364_136_223_846_793_005));
                }
            }));
        }
    }
    helpers
}

struct MidiPipe(Arc<Device>);

impl UsbMidiPipe for MidiPipe {
    fn write(&mut self, data: &[u8]) -> Result<(), UsbError> {
        self.0.write_midi(data).map_err(usb_error)
    }

    fn read(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, UsbError> {
        let mut buffer = [0; 32];
        let read = self.0.read_midi(&mut buffer, timeout).map_err(usb_error)?;
        Ok(read.map(|bytes| buffer[..bytes].to_vec()))
    }
}

fn usb_error(error: AudioError) -> UsbError {
    match error {
        AudioError::Disconnected => UsbError::Disconnected,
        error => UsbError::Other(error.to_string()),
    }
}

/// Reads the temporary patch again and again, and compares each reading with
/// the first. It prints no patch data.
fn read_patches(device: Arc<Device>, over: &AtomicBool) -> TrialResult {
    // This reads one packet at a time, unlike V1's transport, which keeps eight
    // reads waiting. At normal priority a busy PC then loses packets.
    let _priority = ProAudio::start()?;
    let mut transport = UsbMidiTransport::new(MidiPipe(device))?;
    let request =
        DataRequest::new(DeviceId::DEFAULT, PatchSlot::Temporary.base(), PATCH_SPAN)?.to_bytes();
    let mut first: Option<Vec<Vec<u8>>> = None;
    let (mut whole, mut incomplete, mut different) = (0, 0, 0);
    let mut slowest = Duration::ZERO;
    while !over.load(Ordering::Relaxed) {
        let asked = Instant::now();
        transport.send(&request)?;
        let mut blocks = Vec::new();
        while blocks.len() < PATCH_BLOCKS {
            let Some(message) = transport.receive(PATCH_IDLE)? else {
                break;
            };
            if matches!(parse(&message), Ok(Message::DataSet(_))) {
                blocks.push(message);
            }
        }
        slowest = slowest.max(asked.elapsed());
        if blocks.len() < PATCH_BLOCKS {
            incomplete += 1;
        } else if first.as_ref().is_some_and(|first| *first != blocks) {
            different += 1;
        } else {
            whole += 1;
            first.get_or_insert(blocks);
        }
        while !over.load(Ordering::Relaxed) && asked.elapsed() < PATCH_EVERY {
            // Keeps reading, so what is played does not fill the synth's buffer.
            transport.receive(Duration::from_millis(100))?;
        }
    }
    println!("MIDI meanwhile, reading the temporary patch:");
    println!("  the same as the first: {whole}, different: {different}, incomplete: {incomplete}");
    println!("  slowest: {:.0} ms", millis(slowest));
    Ok(())
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// A plain 24-bit stereo WAV file for the trial. The editor's own recorder
/// comes with Task 48.
struct WavFile {
    file: BufWriter<File>,
}

impl WavFile {
    /// Refuses to overwrite a file.
    fn create(path: &Path) -> TrialResult<Self> {
        let mut file = BufWriter::new(File::create_new(path)?);
        file.write_all(&header(0))?;
        Ok(Self { file })
    }

    fn write(mut self, sound: &Receiver<Vec<u8>>) -> std::io::Result<()> {
        let mut bytes = 0u32;
        for packet in sound {
            self.file.write_all(&packet)?;
            bytes = bytes.saturating_add(packet.len() as u32);
        }
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(&header(bytes))?;
        self.file.flush()
    }
}

fn header(bytes: u32) -> Vec<u8> {
    let mut header = Vec::with_capacity(44);
    header.extend_from_slice(b"RIFF");
    header.extend_from_slice(&bytes.saturating_add(36).to_le_bytes());
    header.extend_from_slice(b"WAVEfmt ");
    header.extend_from_slice(&16u32.to_le_bytes());
    // PCM, two channels.
    header.extend_from_slice(&1u16.to_le_bytes());
    header.extend_from_slice(&2u16.to_le_bytes());
    header.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    header.extend_from_slice(&(SAMPLE_RATE * FRAME_BYTES as u32).to_le_bytes());
    header.extend_from_slice(&(FRAME_BYTES as u16).to_le_bytes());
    header.extend_from_slice(&(8 * SAMPLE_BYTES as u16).to_le_bytes());
    header.extend_from_slice(b"data");
    header.extend_from_slice(&bytes.to_le_bytes());
    header
}
