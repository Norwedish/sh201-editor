//! The synth's sound as a whole: the stream over USB, the device it plays on
//! and the recording, each started and stopped when it is wanted.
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
use crate::player::{Choice, Player, Setup, State};
use crate::recorder::{Progress, Recording, Tap};
use crate::ring::{Reader, Writer, ring};
use crate::samples::frames_from_bytes;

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

/// A connected synth: how to start its stream, and a player for its sound.
pub struct Synth {
    pub stream: Box<dyn Fn(OnPacket) -> io::Result<Running> + Send>,
    pub player: Box<dyn Fn(Setup, Reader) -> io::Result<Player> + Send>,
}

/// Whether and where the synth plays on the PC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub on: bool,
    pub choice: Choice,
    /// How much sound waits at first: the last size that was stable.
    pub spare: Duration,
}

/// The volume on the PC, from 0 to 1. It can be set at any moment, without
/// waiting for the [`Sound`] it belongs to.
#[derive(Clone)]
pub struct Level(Arc<AtomicU32>);

impl Level {
    pub fn set(&self, level: f32) {
        self.0.store(level.to_bits(), Ordering::Relaxed);
    }

    fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed))
    }
}

/// The loudest samples since they were last asked for, left and right.
#[derive(Default)]
struct Peaks([AtomicU32; 2]);

impl Peaks {
    fn add(&self, frame: Frame) {
        for (peak, sample) in self.0.iter().zip(frame) {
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
}

/// The stream over USB while it runs.
struct Live {
    running: Running,
    epoch: Instant,
    /// Has the sound while nothing plays it.
    reader: Option<Reader>,
    player: Option<Player>,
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
            level: Level(Arc::new(AtomicU32::new(1f32.to_bits()))),
            peaks: Arc::default(),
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
        View {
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

    /// Has the stream and the player run exactly when they are wanted.
    fn follow_wishes(&mut self) {
        let wanted = self.output.on || self.take.is_some();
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
                });
                self.failed = None;
                self.try_again = None;
            }
            Err(error) => self.fail(error.to_string()),
        }
    }

    /// What happens to every packet, on the stream's thread.
    fn on_packet(&self, mut writer: Writer, epoch: Instant) -> OnPacket {
        let (level, peaks, tap) = (
            self.level.clone(),
            Arc::clone(&self.peaks),
            Arc::clone(&self.tap),
        );
        let mut now = level.get();
        Box::new(move |from, _| {
            // Held elsewhere only while a recording starts or has ended.
            if let Ok(mut tap) = tap.try_lock()
                && let Some(tap) = tap.as_mut()
            {
                tap.record(from);
            }
            let wanted = level.get();
            let frames = frames_from_bytes(from).map(|frame| {
                peaks.add(frame);
                now += (wanted - now) * GLIDE;
                if (wanted - now).abs() < 1e-4 {
                    now = wanted;
                }
                frame.map(|sample| sample * now)
            });
            // Collected first: when the ring is full, because nothing plays,
            // the meter still has to see every frame.
            let mut packet = [[0.0; 2]; MOST_IN_PACKET];
            let mut count = 0;
            for (slot, frame) in packet.iter_mut().zip(frames) {
                *slot = frame;
                count += 1;
            }
            writer.write(packet[..count].iter().copied(), epoch.elapsed());
        })
    }

    /// Stops the stream and the player. A recording ends with it, because of
    /// `why` or of what had ended the stream already. Gives that reason.
    fn stop_stream(&mut self, why: &str) -> String {
        let Some(live) = self.live.take() else {
            return why.to_string();
        };
        drop(live.player);
        let lost = live.running.counters();
        let reason = match live.running.stop() {
            Ok(()) => why.to_string(),
            Err(error) => error.to_string(),
        };
        self.end_take(Some(&reason), lost.bad + lost.lost);
        self.peaks.take();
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
