//! The sound as a whole: the stream over USB, the device that the synth plays
//! on, the PC's sound for the synth, and the recording. Each is started and
//! stopped when it is wanted.
//!
//! [`Sound`] belongs to whoever controls it and is asked for its [`View`] a
//! few times per second, which also lets it notice what ended by itself. The
//! stream's own thread only shares what never makes it wait.

use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use usb_audio::Running;
use usb_audio::format::{FRAME_BYTES, MAX_PACKET, SAMPLE_RATE};

use crate::Frame;
use crate::capturer::{self, Capturer, Flow, Inlet, Origin, Outlet, SynthOn};
use crate::player::{Choice, Player, Setup, State};
use crate::recorder::{Progress, Recording, Tap};
use crate::ring::{Reader, Writer, ring};
use crate::samples::{frames_from_bytes, frames_to_bytes};

/// The frames that can wait for the device: over a third of a second, so this
/// never decides anything.
const RING_FRAMES: usize = 1 << 14;
/// How long it waits before it starts a stream again that failed.
const TRY_AGAIN: Duration = Duration::from_secs(2);
/// How much of the way to a new level each frame goes: there in about 20 ms,
/// without a click.
const GLIDE: f32 = 0.005;
/// The most frames that come at once.
const MOST_IN_PACKET: usize = MAX_PACKET / FRAME_BYTES;

/// What the stream's thread does with each packet, as in
/// [`usb_audio::Stream::step`].
pub type OnPacket = Box<dyn FnMut(&[u8], &mut [u8]) + Send>;

/// A connected synth: how to start its stream, a player for its sound, and a
/// capturer of the PC's.
pub struct Synth {
    pub stream: Box<dyn Fn(OnPacket) -> io::Result<Running> + Send>,
    pub player: Box<dyn Fn(Setup, Reader) -> io::Result<Player> + Send>,
    pub capturer: Box<dyn Fn(capturer::Setup) -> io::Result<Capturer> + Send>,
}

/// Whether the synth gets the PC's sound, and which.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    pub on: bool,
    pub origin: Origin,
    /// How much sound waits at first: the last size that was stable.
    pub spare: Duration,
}

/// Whether and where the synth plays on the PC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub on: bool,
    pub choice: Choice,
    /// How much sound waits at first: the last size that was stable.
    pub spare: Duration,
}

/// A volume, from 0 to 1. It can be set at any moment, without waiting for the
/// [`Sound`] it belongs to.
#[derive(Clone)]
pub struct Level(Arc<AtomicU32>);

impl Default for Level {
    fn default() -> Self {
        Self(Arc::new(AtomicU32::new(1f32.to_bits())))
    }
}

impl Level {
    pub fn set(&self, level: f32) {
        self.0.store(level.to_bits(), Ordering::Relaxed);
    }

    fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
}

/// A level that goes to where it is set without a click.
struct Glide {
    level: Level,
    now: f32,
}

impl Glide {
    fn new(level: Level) -> Self {
        let now = level.get();
        Self { level, now }
    }

    fn apply(&mut self, frames: &mut [Frame]) {
        let wanted = self.level.get();
        for frame in frames {
            self.now += (wanted - self.now) * GLIDE;
            if (wanted - self.now).abs() < 1e-4 {
                self.now = wanted;
            }
            *frame = frame.map(|sample| sample * self.now);
        }
    }
}

/// The loudest samples since they were last asked for, left and right.
#[derive(Default)]
struct Peaks([AtomicU32; 2]);

impl Peaks {
    fn add(&self, frames: &[Frame]) {
        for (peak, sample) in frames.iter().flat_map(|frame| self.0.iter().zip(frame)) {
            // The bits of positive numbers are in the numbers' order.
            peak.fetch_max(sample.abs().to_bits(), Ordering::Relaxed);
        }
    }

    fn take(&self) -> [f32; 2] {
        let take = |peak: &AtomicU32| f32::from_bits(peak.swap(0, Ordering::Relaxed));
        [take(&self.0[0]), take(&self.0[1])]
    }
}

/// A recording that runs, or the last one that ended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recorded {
    pub running: bool,
    pub progress: Progress,
    /// How much of it is silent because it never arrived, or because the disk
    /// was too slow.
    pub missing: Duration,
}

impl Recorded {
    /// `lost` packets of a millisecond never arrived during it.
    fn new(running: bool, progress: Progress, lost: u64) -> Self {
        let too_slow = Duration::from_secs_f64(progress.missed as f64 / f64::from(SAMPLE_RATE));
        Self {
            running,
            progress,
            missing: Duration::from_millis(lost) + too_slow,
        }
    }
}

/// What there is to show.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    /// Whether a synth with sound is connected.
    pub attached: bool,
    pub on: bool,
    /// What the player does. `None` while the synth does not play on the PC.
    pub state: Option<State>,
    /// Why the stream over USB failed. It is started again after a moment.
    pub failed: Option<String>,
    pub latency: Duration,
    /// What to begin with the next time.
    pub spare: Duration,
    pub dropouts: u64,
    /// The loudest samples since the last view, before the level.
    pub peaks: [f32; 2],
    pub recorded: Option<Recorded>,
    pub input: InputView,
}

/// The way to the synth in a [`View`].
#[derive(Debug, Clone, PartialEq)]
pub struct InputView {
    pub on: bool,
    /// What the capturer does. `None` while the synth gets no sound.
    pub state: Option<capturer::State>,
    /// Up to the packet for the synth, without the packets before it.
    pub latency: Duration,
    /// What to begin with the next time.
    pub spare: Duration,
    pub dropouts: u64,
    /// The loudest samples since the last view, before the level.
    pub peaks: [f32; 2],
}

/// The stream over USB while it runs.
struct Live {
    running: Running,
    epoch: Instant,
    /// Has the sound while nothing plays it.
    reader: Option<Reader>,
    player: Option<Player>,
    capturer: Option<Capturer>,
}

impl Live {
    /// The packets that never arrived well.
    fn lost(&self) -> u64 {
        let counters = self.running.counters();
        counters.bad + counters.lost
    }
}

struct Take {
    recording: Recording,
    /// The packets that were lost before it started.
    lost_before: u64,
}

pub struct Sound {
    output: Output,
    level: Level,
    peaks: Arc<Peaks>,
    input: Input,
    input_level: Level,
    input_peaks: Arc<Peaks>,
    inlet: Arc<Inlet>,
    /// Where the synth plays, so that its own sound does not go back to it.
    synth_on: Arc<SynthOn>,
    /// Shared with the stream's thread, which never waits for it.
    tap: Arc<Mutex<Option<Tap>>>,
    synth: Option<Synth>,
    live: Option<Live>,
    take: Option<Take>,
    /// The last recording that ended.
    ended: Option<Recorded>,
    failed: Option<String>,
    try_again: Option<Instant>,
}

impl Default for Sound {
    fn default() -> Self {
        Self {
            output: Output {
                on: false,
                choice: Choice::Default,
                spare: Duration::from_millis(3),
            },
            level: Level::default(),
            peaks: Arc::default(),
            input: Input {
                on: false,
                origin: Origin::Everything,
                spare: Duration::from_millis(3),
            },
            input_level: Level::default(),
            input_peaks: Arc::default(),
            inlet: Arc::default(),
            synth_on: Arc::default(),
            tap: Arc::default(),
            synth: None,
            live: None,
            take: None,
            ended: None,
            failed: None,
            try_again: None,
        }
    }
}

impl Sound {
    pub fn level(&self) -> Level {
        self.level.clone()
    }

    /// The level of the PC's sound to the synth.
    pub fn input_level(&self) -> Level {
        self.input_level.clone()
    }

    /// A synth is connected. If its sound is wanted, it starts.
    pub fn attach(&mut self, synth: Synth) {
        self.detach();
        self.synth = Some(synth);
        self.follow_wishes();
    }

    /// The synth is gone, or about to be. A recording ends with what arrived.
    /// Once this returns, nothing uses the synth any more.
    pub fn detach(&mut self) {
        self.stop_stream("the SH-201 was disconnected");
        self.synth = None;
        self.failed = None;
        self.try_again = None;
    }

    pub fn set_output(&mut self, output: Output) {
        if output == self.output {
            return;
        }
        let elsewhere = output.choice != self.output.choice;
        self.output = output;
        // Before it plays there.
        self.synth_on
            .set(self.output.on.then(|| self.output.choice.clone()));
        if (elsewhere || !self.output.on)
            && let Some(live) = &mut self.live
            && let Some(player) = live.player.take()
        {
            live.reader = player.stop();
            if live.reader.is_none() {
                // The player's thread failed and took the sound with it.
                self.stop_stream("the sound to the PC stopped");
            }
        }
        self.follow_wishes();
    }

    pub fn set_input(&mut self, input: Input) {
        if input == self.input {
            return;
        }
        let other = input.origin != self.input.origin;
        self.input = input;
        if (other || !self.input.on)
            && let Some(live) = &mut self.live
        {
            live.capturer = None;
        }
        self.follow_wishes();
    }

    /// Records to `name`.wav in `folder`, also while nothing plays on the PC.
    pub fn record(&mut self, folder: &Path, name: &str) -> Result<(), String> {
        if self.synth.is_none() {
            return Err("the SH-201 is not connected over USB".to_string());
        }
        if self.take.is_some() {
            return Err("a recording is already running".to_string());
        }
        if self.live.is_none() {
            self.start_stream();
        }
        let Some(live) = &self.live else {
            let reason = self.failed.clone();
            return Err(reason.unwrap_or_else(|| "the SH-201 sends no sound".to_string()));
        };
        let lost_before = live.lost();
        let started = Recording::start(folder, name).map_err(|error| error.to_string());
        let (tap, recording) = match started {
            Ok(started) => started,
            Err(error) => {
                self.follow_wishes();
                return Err(error);
            }
        };
        self.ended = None;
        self.take = Some(Take {
            recording,
            lost_before,
        });
        self.set_tap(Some(tap));
        Ok(())
    }

    pub fn stop_recording(&mut self) {
        self.end_take(None, self.lost());
        self.follow_wishes();
    }

    /// What there is to show. It also ends or starts again what stopped by
    /// itself, so it has to be asked regularly.
    pub fn view(&mut self) -> View {
        self.look_after();
        let status = self
            .live
            .as_ref()
            .and_then(|live| live.player.as_ref())
            .map(Player::status);
        if let Some(status) = &status {
            self.output.spare = status.spare;
        }
        let input = self.input_view();
        View {
            input,
            attached: self.synth.is_some(),
            on: self.output.on,
            latency: status
                .as_ref()
                .map_or(Duration::ZERO, |status| status.latency),
            dropouts: status.as_ref().map_or(0, |status| status.counters.dropouts),
            state: status.map(|status| status.state),
            failed: self.failed.clone(),
            spare: self.output.spare,
            peaks: self.peaks.take(),
            recorded: match &self.take {
                Some(take) => {
                    let lost = self.lost() - take.lost_before;
                    Some(Recorded::new(true, take.recording.progress(), lost))
                }
                None => self.ended.clone(),
            },
        }
    }

    fn input_view(&mut self) -> InputView {
        let capturer = self.live.as_ref().and_then(|live| live.capturer.as_ref());
        let status = capturer.map(Capturer::status);
        let sending = status
            .as_ref()
            .filter(|status| status.state == capturer::State::Sending);
        let flow = self.inlet.flow();
        // Zero before the stream took anything.
        let flows = sending.filter(|_| flow != Flow::default());
        if flows.is_some() {
            self.input.spare = flow.spare;
        }
        InputView {
            on: self.input.on,
            latency: flows.map_or(Duration::ZERO, |status| status.latency + flow.latency),
            spare: self.input.spare,
            dropouts: flow.dropouts,
            peaks: self.input_peaks.take(),
            state: status.map(|status| status.state),
        }
    }

    fn look_after(&mut self) {
        let disk = self
            .take
            .as_ref()
            .and_then(|take| take.recording.progress().failed);
        if disk.is_some() {
            self.stop_recording();
        }
        if self
            .live
            .as_ref()
            .is_some_and(|live| !live.running.is_running())
        {
            let reason = self.stop_stream("the sound over USB stopped");
            self.fail(reason);
        }
        if self.try_again.is_some_and(|at| Instant::now() >= at) {
            self.follow_wishes();
        }
    }

    /// Has the stream and its two ends run exactly when they are wanted.
    fn follow_wishes(&mut self) {
        let wanted = self.output.on || self.input.on || self.take.is_some();
        if !wanted {
            self.stop_stream("nobody wants it");
            self.failed = None;
            self.try_again = None;
            return;
        }
        if self.synth.is_none() {
            return;
        }
        if self.live.is_none() {
            self.start_stream();
        }
        let (Some(live), Some(synth)) = (&mut self.live, &self.synth) else {
            return;
        };
        if self.input.on && live.capturer.is_none() {
            let setup = capturer::Setup {
                origin: self.input.origin.clone(),
                epoch: live.epoch,
                spare: self.input.spare,
                synth_on: Arc::clone(&self.synth_on),
                inlet: Arc::clone(&self.inlet),
            };
            match (synth.capturer)(setup) {
                Ok(capturer) => live.capturer = Some(capturer),
                Err(error) => {
                    let reason = self.stop_stream(&error.to_string());
                    self.fail(reason);
                    return;
                }
            }
        }
        if self.output.on
            && live.player.is_none()
            && let Some(reader) = live.reader.take()
        {
            let setup = Setup {
                choice: self.output.choice.clone(),
                epoch: live.epoch,
                spare: self.output.spare,
            };
            match (synth.player)(setup, reader) {
                Ok(player) => live.player = Some(player),
                Err(error) => {
                    let reason = self.stop_stream(&error.to_string());
                    self.fail(reason);
                }
            }
        }
    }

    fn start_stream(&mut self) {
        let Some(synth) = &self.synth else {
            return;
        };
        let epoch = Instant::now();
        let (writer, reader) = ring(RING_FRAMES);
        match (synth.stream)(self.on_packet(writer, epoch)) {
            Ok(running) => {
                self.live = Some(Live {
                    running,
                    epoch,
                    reader: Some(reader),
                    player: None,
                    capturer: None,
                });
                self.failed = None;
                self.try_again = None;
            }
            Err(error) => self.fail(error.to_string()),
        }
    }

    /// What happens to every packet, on the stream's thread.
    fn on_packet(&self, mut writer: Writer, epoch: Instant) -> OnPacket {
        let (peaks, tap) = (Arc::clone(&self.peaks), Arc::clone(&self.tap));
        let mut level = Glide::new(self.level.clone());
        let mut outlet = Outlet::new(Arc::clone(&self.inlet));
        let input_peaks = Arc::clone(&self.input_peaks);
        let mut input_level = Glide::new(self.input_level.clone());
        Box::new(move |from, to| {
            // Held elsewhere only while a recording starts or has ended.
            if let Ok(mut tap) = tap.try_lock()
                && let Some(tap) = tap.as_mut()
            {
                tap.record(from);
            }
            let mut packet = [[0.0; 2]; MOST_IN_PACKET];
            let mut count = 0;
            for (slot, frame) in packet.iter_mut().zip(frames_from_bytes(from)) {
                *slot = frame;
                count += 1;
            }
            let frames = &mut packet[..count];
            let now = epoch.elapsed();
            peaks.add(frames);
            level.apply(frames);
            writer.write(frames.iter().copied(), now);

            outlet.fill(frames, now);
            input_peaks.add(frames);
            input_level.apply(frames);
            frames_to_bytes(frames, to);
        })
    }

    /// Stops the stream and the player. A recording ends with it, because of
    /// `why` or of what had ended the stream already. Gives that reason.
    fn stop_stream(&mut self, why: &str) -> String {
        let Some(live) = self.live.take() else {
            return why.to_string();
        };
        drop(live.player);
        drop(live.capturer);
        let lost = live.running.counters();
        let reason = match live.running.stop() {
            Ok(()) => why.to_string(),
            Err(error) => error.to_string(),
        };
        self.end_take(Some(&reason), lost.bad + lost.lost);
        self.peaks.take();
        self.input_peaks.take();
        reason
    }

    /// Shows why there is no sound, and has it tried again.
    fn fail(&mut self, reason: String) {
        self.failed = Some(reason);
        self.try_again = Some(Instant::now() + TRY_AGAIN);
    }

    fn set_tap(&self, tap: Option<Tap>) {
        *self.tap.lock().unwrap_or_else(PoisonError::into_inner) = tap;
    }

    /// Ends the recording, if any. `reason` is why, if nobody asked for it,
    /// and `lost` the packets that the stream lost so far.
    fn end_take(&mut self, reason: Option<&str>, lost: u64) {
        let Some(take) = self.take.take() else {
            return;
        };
        self.set_tap(None);
        let mut progress = take.recording.stop();
        if let Some(reason) = reason {
            progress.failed.get_or_insert_with(|| reason.to_string());
        }
        self.ended = Some(Recorded::new(false, progress, lost - take.lost_before));
    }

    fn lost(&self) -> u64 {
        self.live.as_ref().map_or(0, Live::lost)
    }
}
