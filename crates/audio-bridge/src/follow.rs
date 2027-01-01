//! The converter between two clocks. The SH-201 and a sound device each have
//! their own, so one always takes sound a little faster than the other brings
//! it. The converter measures how much sound waits in between, and stretches
//! the sound by a few millionths so that this stays the same.
//!
//! What waits is the latency, so it is kept small. When it proves too small,
//! there is a dropout, and it grows by a step.

use std::fmt;
use std::time::Duration;

use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{
    Adjustable, Async, FixedAsync, Indexing, Resampler, Resizable, SincInterpolationParameters,
    SincInterpolationType, WindowFunction,
};

use crate::Frame;
use crate::ring::{Reader, Writer, ring};

/// The converter's filter: points and cutoff. Measured from 44.1 kHz: within
/// 0.3 dB up to 20 kHz, everything that does not belong below -110 dB, and a
/// delay of 0.7 ms.
const POINTS: usize = 64;
const CUTOFF: f32 = 0.97;
const OVERSAMPLING: usize = 256;
/// The most frames that are converted at once. More are done in parts.
const MOST_AT_ONCE: usize = 4096;
/// The frames that can wait: over a second, so this never decides anything.
const RING_FRAMES: usize = 1 << 16;

/// How quickly the converter follows, in radians per second. The two clocks
/// differ by a constant amount, so it can be slow, and the pitch steady.
const SPEED: f64 = 0.2;
/// The measurement is an average over about this many seconds.
const AVERAGE_OVER: f64 = 1.0;
/// The most the sound is stretched: 3.5 hundredths of a semitone. Quartz
/// clocks need a tenth of it.
const MOST_STRETCH: f64 = 0.002;

/// How much the waiting sound grows after a dropout.
const STEP: Duration = Duration::from_millis(2);
/// Without sound for longer than this, it is a pause, if there can be any.
const PAUSE: Duration = Duration::from_millis(100);
/// How much too much may wait before the rest is left out.
const EXCESS: Duration = Duration::from_millis(20);
/// Frames over which the sound fades in or out around a dropout.
const FADE: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgeError(String);

impl fmt::Display for BridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the sound cannot be converted: {}", self.0)
    }
}

impl std::error::Error for BridgeError {}

/// How much sound waits, besides what one side brings at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// At the start: the last size that was stable.
    pub spare: Duration,
    /// Dropouts let it grow up to this.
    pub most: Duration,
    /// Whether the other side may bring nothing for a while, as when nothing
    /// plays. That is no dropout.
    pub pauses: bool,
}

/// What went wrong so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counters {
    /// How often there was nothing left to give.
    pub dropouts: u64,
    /// How often so much waited that a part was left out.
    pub skips: u64,
}

impl Counters {
    /// Both together.
    pub fn and(self, other: Self) -> Self {
        Self {
            dropouts: self.dropouts + other.dropouts,
            skips: self.skips + other.skips,
        }
    }
}

/// Converts from one sample rate to another.
pub struct Converter {
    inner: Async<f32>,
    from: f64,
    to: f64,
}

impl Converter {
    pub fn new(from: u32, to: u32) -> Result<Self, BridgeError> {
        if from == 0 || to == 0 {
            return Err(BridgeError("a sample rate of zero".to_string()));
        }
        let (from, to) = (f64::from(from), f64::from(to));
        let parameters = SincInterpolationParameters::new(POINTS, WindowFunction::BlackmanHarris)
            .f_cutoff(CUTOFF)
            .oversampling_factor(OVERSAMPLING)
            .interpolation(SincInterpolationType::Cubic);
        let inner = Async::new_sinc(
            to / from,
            1.0 + 2.0 * MOST_STRETCH,
            &parameters,
            MOST_AT_ONCE,
            2,
            FixedAsync::Output,
        )
        .map_err(|error| BridgeError(error.to_string()))?;
        Ok(Self { inner, from, to })
    }
}

/// The two ends of a bridge between two clocks: one thread writes frames at
/// `from` Hz, another takes them at `to` Hz.
pub fn bridge(from: u32, to: u32, settings: Settings) -> Result<(Writer, Follower), BridgeError> {
    let converter = Converter::new(from, to)?;
    let (writer, reader) = ring(RING_FRAMES);
    Ok((writer, Follower::new(reader, converter, settings)))
}

/// The side that takes the sound, at its own pace.
pub struct Follower {
    reader: Reader,
    converter: Async<f32>,
    input: Vec<Frame>,
    from: f64,
    to: f64,
    spare: Duration,
    most: Duration,
    pauses: bool,
    /// Since when nothing was left, until it is known whether that is a pause.
    dry_since: Option<Duration>,
    /// False until enough waits, at the start and after a dropout.
    playing: bool,
    /// The most frames that ever arrived at once.
    largest_write: usize,
    /// How much too much waits, on average, in seconds.
    off: f64,
    /// What the clocks turned out to differ, as a part of one.
    clock_difference: f64,
    /// How long a frame waits, on average, in seconds.
    waiting: f64,
    /// How many frames of the fade-in are done.
    faded_in: usize,
    counters: Counters,
}

impl Follower {
    pub fn new(reader: Reader, converter: Converter, settings: Settings) -> Self {
        let Converter { inner, from, to } = converter;
        Self {
            reader,
            input: vec![[0.0; 2]; inner.input_frames_max()],
            converter: inner,
            from,
            to,
            spare: settings.spare.min(settings.most),
            most: settings.most,
            pauses: settings.pauses,
            dry_since: None,
            playing: false,
            largest_write: 0,
            off: 0.0,
            clock_difference: 0.0,
            waiting: 0.0,
            faded_in: 0,
            counters: Counters::default(),
        }
    }

    /// The frames that nobody took yet, for another follower.
    pub fn into_reader(self) -> Reader {
        self.reader
    }

    /// Fills `out` with the next frames, or silence when there are none.
    /// `now` counts from the same moment as that of [`Writer::write`].
    pub fn fill(&mut self, out: &mut [Frame], now: Duration) {
        for part in out.chunks_mut(MOST_AT_ONCE) {
            self.fill_part(part, now);
        }
    }

    pub fn counters(&self) -> Counters {
        self.counters
    }

    /// How much sound waits now besides what arrives at a time, to start with
    /// the next time.
    pub fn spare(&self) -> Duration {
        self.spare
    }

    /// How long the sound takes from [`Writer::write`] to here, on average.
    pub fn latency(&self) -> Duration {
        let filter = POINTS as f64 / 2.0 / self.from;
        Duration::from_secs_f64((self.waiting + filter).max(0.0))
    }

    fn fill_part(&mut self, out: &mut [Frame], now: Duration) {
        if !self.reader.is_empty()
            && let Some(since) = self.dry_since.take()
            && now.saturating_sub(since) < PAUSE
        {
            self.dropped_out();
        }
        let mut waiting = self.waiting_frames(now);
        let goal = self.spare.as_secs_f64() * self.from + self.largest_write as f64;
        if !self.playing {
            let Some(skipped) = self.start(waiting - goal, out.len()) else {
                out.fill([0.0; 2]);
                return;
            };
            waiting -= skipped as f64;
        }
        let taken = out.len() as f64 * self.from / self.to;
        let excess = waiting - taken - goal;
        self.follow(excess, out.len());
        // Between two calls, what waits grows back by what was taken.
        let wait = (waiting - taken / 2.0) / self.from;
        self.waiting += (wait - self.waiting) * self.average_part(out.len());

        let needed = self.needed(out.len());
        let count = self.reader.read(&mut self.input[..needed]);
        self.fade_in(count);
        if !self.convert(count, out) {
            out.fill([0.0; 2]);
            self.playing = false;
            return;
        }
        if count < needed {
            // What the filter still holds comes out too.
            let sound = (count + POINTS / 2) as f64 * self.to / self.from;
            fade_out(out, sound as usize);
            self.playing = false;
            if self.pauses {
                self.dry_since = Some(now);
            } else {
                self.dropped_out();
            }
        } else if excess > EXCESS.as_secs_f64() * self.from {
            let end = out.len();
            fade_out(out, end);
            self.playing = false;
            self.counters.skips += 1;
        }
    }

    fn dropped_out(&mut self) {
        self.counters.dropouts += 1;
        self.spare = (self.spare + STEP).min(self.most);
    }

    /// The frames that wait, with the part of the next ones that the other
    /// side already has. Without that part, the number would jump each time
    /// frames arrive, and the pitch would follow it.
    fn waiting_frames(&mut self, now: Duration) -> f64 {
        let waiting = self.reader.len();
        let (at, frames) = self.reader.last_write();
        self.largest_write = self.largest_write.max(frames);
        let since = now.saturating_sub(at).as_secs_f64() * self.from;
        waiting as f64 + since.min(self.largest_write as f64)
    }

    /// Starts when enough waits for `frames` frames and the goal after them,
    /// and gives how much was left out, which would only be latency.
    fn start(&mut self, above_goal: f64, frames: usize) -> Option<usize> {
        self.converter.reset();
        // The clocks still differ as they did.
        self.stretch(self.clock_difference, false);
        let surplus = above_goal - self.needed(frames) as f64;
        if surplus < 0.0 || self.reader.is_empty() {
            return None;
        }
        self.playing = true;
        self.off = 0.0;
        self.faded_in = 0;
        Some(self.reader.skip(surplus as usize))
    }

    /// The frames the converter needs for `frames` more.
    fn needed(&mut self, frames: usize) -> usize {
        // Fails only for zero or more than `MOST_AT_ONCE`, which `fill` does
        // not ask for.
        let _ = self.converter.set_chunk_size(frames);
        self.converter.input_frames_next()
    }

    /// Adjusts the stretch to what waits too much: a control loop with a
    /// proportional and an integral part, critically damped.
    fn follow(&mut self, excess: f64, frames: usize) {
        self.off += (excess / self.from - self.off) * self.average_part(frames);
        let time = frames as f64 / self.to;
        self.clock_difference = (self.clock_difference + SPEED * SPEED * self.off * time)
            .clamp(-MOST_STRETCH, MOST_STRETCH);
        self.stretch(self.clock_difference + 2.0 * SPEED * self.off, true);
    }

    /// The weight of `frames` frames in an average over `AVERAGE_OVER`.
    fn average_part(&self, frames: usize) -> f64 {
        let time = frames as f64 / self.to;
        time / (AVERAGE_OVER + time)
    }

    /// Takes the waiting sound faster by a part of one, or slower.
    fn stretch(&mut self, faster: f64, gradually: bool) {
        let faster = faster.clamp(-MOST_STRETCH, MOST_STRETCH);
        // Fails only outside the range given when it was made.
        let _ = self
            .converter
            .set_resample_ratio_relative(1.0 / (1.0 + faster), gradually);
    }

    /// Converts the first `count` frames of `input`, followed by silence.
    fn convert(&mut self, count: usize, out: &mut [Frame]) -> bool {
        let (held, frames) = (self.input.len(), out.len());
        let Ok(input) = InterleavedSlice::new(self.input.as_flattened(), 2, held) else {
            return false;
        };
        let Ok(mut output) = InterleavedSlice::new_mut(out.as_flattened_mut(), 2, frames) else {
            return false;
        };
        let part = Indexing::new().partial_len(count);
        self.converter
            .process_into_buffer(&input, &mut output, Some(&part))
            .is_ok()
    }

    /// Fades in the first frames after a start, before the filter, which would
    /// otherwise make a click of their sudden beginning.
    fn fade_in(&mut self, count: usize) {
        for frame in self.input[..count].iter_mut().take(FADE - self.faded_in) {
            let level = self.faded_in as f32 / FADE as f32;
            *frame = frame.map(|sample| sample * level);
            self.faded_in += 1;
        }
    }
}

/// Fades out so that the sound is silent from frame `end` on.
fn fade_out(out: &mut [Frame], end: usize) {
    let end = end.min(out.len());
    out[end..].fill([0.0; 2]);
    let length = FADE.min(end);
    for (index, frame) in out[end - length..end].iter_mut().enumerate() {
        let level = 1.0 - (index + 1) as f32 / length as f32;
        *frame = frame.map(|sample| sample * level);
    }
}
